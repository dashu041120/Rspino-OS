# RspinoOS - 内存管理设计

## 概述

内存管理是操作系统的核心子系统，负责：
1. 物理内存的分配与回收
2. 虚拟地址空间管理
3. 页表管理与地址转换
4. 用户内存操作 (brk, mmap, munmap)

---

## 内存布局

### 物理内存布局 (QEMU virt)

```
0x0000_0000 - 0x8000_0000  : 设备 MMIO 区域
0x8000_0000 - 0x8020_0000  : OpenSBI (2 MB)
0x8020_0000 - 0x8800_0000  : 内核代码与数据 (~96 MB)
0x8800_0000 - 0xC000_0000  : 可用物理内存 (~896 MB)
```

### 虚拟地址布局 (Sv39)

```
用户空间 (0x0000_0000_0000_0000 - 0x0000_003F_FFFF_FFFF):
┌─────────────────────────────────────────┐ 0x0000_003F_FFFF_FFFF
│              User Stack                  │ ↓ 向下增长
├─────────────────────────────────────────┤ 0x0000_003F_FFF0_0000
│                 ...                      │
├─────────────────────────────────────────┤
│              mmap 区域                   │ (动态分配)
├─────────────────────────────────────────┤
│                 ...                      │
├─────────────────────────────────────────┤
│              User Heap (brk)             │ ↑ 向上增长
├─────────────────────────────────────────┤ 程序 BSS 结束处
│              .bss                        │
├─────────────────────────────────────────┤
│              .data                       │
├─────────────────────────────────────────┤
│              .rodata                     │
├─────────────────────────────────────────┤
│              .text                       │
└─────────────────────────────────────────┘ 0x0000_0000_0001_0000

内核空间 (0xFFFF_FFC0_0000_0000 - 0xFFFF_FFFF_FFFF_FFFF):
┌─────────────────────────────────────────┐
│         Kernel Direct Mapping            │
│      (物理内存直接映射)                   │
└─────────────────────────────────────────┘
```

---

## 物理页帧分配器

### 设计选择

使用**栈式分配器**，简单高效：
- 空闲页帧以栈形式管理
- O(1) 分配和回收
- 内存开销低

### 数据结构

```rust
pub struct FrameAllocator {
    // 空闲页帧栈
    free_frames: Vec<PhysAddr>,
    // 已分配页帧数
    allocated: usize,
    // 可用物理内存范围
    start: PhysAddr,
    end: PhysAddr,
}

impl FrameAllocator {
    /// 分配一个物理页帧
    pub fn alloc(&mut self) -> Option<PhysAddr> {
        self.free_frames.pop().map(|pa| {
            self.allocated += 1;
            pa
        })
    }
    
    /// 回收一个物理页帧
    pub fn dealloc(&mut self, pa: PhysAddr) {
        assert!(pa >= self.start && pa < self.end);
        self.free_frames.push(pa);
        self.allocated -= 1;
    }
    
    /// 分配连续的物理页帧 (用于大块分配)
    pub fn alloc_contiguous(&mut self, count: usize) -> Option<PhysAddr> {
        // 简化实现：不保证连续性，仅用于小块分配
        // 大块分配可在初始化时预留
        todo!()
    }
}
```

---

## 页表管理

### Sv39 页表格式

RISC-V Sv39 使用 3 级页表：
- 虚拟地址: 39 位有效
- 页大小: 4 KB (支持 2 MB 和 1 GB 大页)
- 每级页表: 512 个页表项 (PTE)

```
虚拟地址格式 (39位):
┌─────────────────────────────────────────────────────┐
│ VPN[2] (9) │ VPN[1] (9) │ VPN[0] (9) │ Offset (12) │
└─────────────────────────────────────────────────────┘

页表项格式 (64位):
┌────────────────────────────────────────────────────────┐
│ Reserved │ PPN[2] │ PPN[1] │ PPN[0] │ RSW │ D A G U X W R V │
│  (10)    │  (26)  │  (9)   │  (9)   │ (2) │      (8)        │
└────────────────────────────────────────────────────────┘
```

### 页表实现

```rust
pub struct PageTable {
    root: PhysAddr,  // 根页表物理地址
}

impl PageTable {
    /// 创建新页表
    pub fn new() -> Self {
        let frame = FRAME_ALLOCATOR.lock().alloc().expect("OOM");
        // 清零
        unsafe { core::ptr::write_bytes(phys_to_virt(frame) as *mut u8, 0, PAGE_SIZE); }
        Self { root: frame }
    }
    
    /// 映射虚拟地址到物理地址
    pub fn map(&mut self, va: VirtAddr, pa: PhysAddr, flags: PTEFlags) -> Result<(), MapError> {
        let vpn = [
            (va.0 >> 12) & 0x1FF,
            (va.0 >> 21) & 0x1FF,
            (va.0 >> 30) & 0x1FF,
        ];
        
        let mut ppn = self.root.0 >> 12;
        
        for level in (1..3).rev() {
            let pte = self.get_pte_mut(ppn, vpn[level]);
            if !pte.is_valid() {
                // 分配新的页表页
                let frame = FRAME_ALLOCATOR.lock().alloc().ok_or(MapError::OOM)?;
                unsafe { core::ptr::write_bytes(phys_to_virt(frame) as *mut u8, 0, PAGE_SIZE); }
                *pte = PTE::new(frame.0 >> 12, PTEFlags::V);
            }
            ppn = pte.ppn();
        }
        
        let pte = self.get_pte_mut(ppn, vpn[0]);
        *pte = PTE::new(pa.0 >> 12, flags | PTEFlags::V);
        
        Ok(())
    }
    
    /// 取消映射
    pub fn unmap(&mut self, va: VirtAddr) -> Result<PhysAddr, UnmapError> {
        // ... 实现省略
    }
    
    /// 查询映射
    pub fn translate(&self, va: VirtAddr) -> Option<PhysAddr> {
        // ... 实现省略
    }
}
```

---

## 地址空间管理

### 虚拟内存区域 (VMA)

```rust
#[derive(Clone)]
pub struct VmArea {
    /// 起始虚拟地址 (页对齐)
    pub start: VirtAddr,
    /// 结束虚拟地址 (不包含)
    pub end: VirtAddr,
    /// 权限标志
    pub perm: MapPermission,
    /// 映射类型
    pub map_type: MapType,
    /// 关联的文件 (若为文件映射)
    pub file: Option<Arc<dyn File>>,
    /// 文件偏移
    pub file_offset: usize,
}

pub enum MapType {
    /// 恒等映射 (仅内核使用)
    Identical,
    /// 帧分配映射
    Framed,
    /// 匿名映射 (懒分配)
    Anonymous,
    /// 文件映射
    File,
}
```

### 地址空间

```rust
pub struct MemorySet {
    /// 页表
    page_table: PageTable,
    /// 虚拟内存区域列表
    areas: BTreeMap<VirtAddr, VmArea>,
    /// 当前 brk 位置
    brk: VirtAddr,
    /// brk 起始位置 (程序加载后确定)
    brk_start: VirtAddr,
    /// mmap 分配位置
    mmap_base: VirtAddr,
}

impl MemorySet {
    /// 创建内核地址空间
    pub fn new_kernel() -> Self {
        let mut ms = Self::new();
        // 映射内核代码段、数据段
        // 映射设备 MMIO
        // 直接映射物理内存
        ms
    }
    
    /// 从 ELF 创建用户地址空间
    pub fn from_elf(elf_data: &[u8]) -> (Self, VirtAddr, VirtAddr) {
        let mut ms = Self::new();
        // 解析 ELF，映射各段
        // 返回 (地址空间, 入口点, brk起始)
        todo!()
    }
    
    /// fork 时复制地址空间
    pub fn fork(&self) -> Self {
        let mut new_ms = Self::new();
        for (_, area) in &self.areas {
            new_ms.push(area.clone(), true);  // 深拷贝数据
        }
        new_ms.brk = self.brk;
        new_ms.brk_start = self.brk_start;
        new_ms
    }
}
```

---

## brk 实现

```rust
impl MemorySet {
    pub fn brk(&self) -> VirtAddr {
        self.brk
    }
    
    pub fn expand_brk(&mut self, new_brk: VirtAddr) -> Result<(), BrkError> {
        if new_brk < self.brk_start {
            return Err(BrkError::InvalidAddress);
        }
        
        let old_brk = self.brk;
        let old_end = page_ceil(old_brk);
        let new_end = page_ceil(new_brk);
        
        if new_end > old_end {
            // 需要分配新页面
            let area = VmArea {
                start: old_end,
                end: new_end,
                perm: MapPermission::R | MapPermission::W | MapPermission::U,
                map_type: MapType::Anonymous,
                file: None,
                file_offset: 0,
            };
            self.push_lazy(area)?;  // 懒分配
        }
        
        self.brk = new_brk;
        Ok(())
    }
    
    pub fn shrink_brk(&mut self, new_brk: VirtAddr) -> Result<(), BrkError> {
        let old_brk = self.brk;
        let old_end = page_ceil(old_brk);
        let new_end = page_ceil(new_brk);
        
        if new_end < old_end {
            // 回收页面
            self.unmap_range(new_end, old_end)?;
        }
        
        self.brk = new_brk.max(self.brk_start);
        Ok(())
    }
}
```

---

## mmap/munmap 实现

```rust
impl MemorySet {
    pub fn mmap_anonymous(
        &mut self, 
        hint: VirtAddr, 
        len: usize, 
        perm: MapPermission
    ) -> Result<VirtAddr, MmapError> {
        let len = page_ceil_size(len);
        let start = self.find_free_area(hint, len)?;
        
        let area = VmArea {
            start,
            end: start + len,
            perm: perm | MapPermission::U,
            map_type: MapType::Anonymous,
            file: None,
            file_offset: 0,
        };
        
        self.push_lazy(area)?;
        Ok(start)
    }
    
    pub fn mmap_file(
        &mut self,
        hint: VirtAddr,
        len: usize,
        perm: MapPermission,
        file: Arc<dyn File>,
        offset: usize,
    ) -> Result<VirtAddr, MmapError> {
        let len = page_ceil_size(len);
        let start = self.find_free_area(hint, len)?;
        
        let area = VmArea {
            start,
            end: start + len,
            perm: perm | MapPermission::U,
            map_type: MapType::File,
            file: Some(file),
            file_offset: offset,
        };
        
        self.push_lazy(area)?;
        Ok(start)
    }
    
    pub fn munmap(&mut self, addr: VirtAddr, len: usize) -> Result<(), MunmapError> {
        let start = page_floor(addr);
        let end = page_ceil(addr + len);
        
        self.unmap_range(start, end)
    }
    
    /// 查找空闲地址区域
    fn find_free_area(&self, hint: VirtAddr, len: usize) -> Result<VirtAddr, MmapError> {
        // 从 mmap_base 向上查找
        let mut addr = if hint.0 != 0 { hint } else { self.mmap_base };
        
        for (_, area) in self.areas.range(addr..) {
            if addr + len <= area.start {
                return Ok(addr);
            }
            addr = area.end;
        }
        
        // 检查是否超出用户空间
        if addr + len <= USER_SPACE_END {
            Ok(addr)
        } else {
            Err(MmapError::NoSpace)
        }
    }
}
```

---

## 缺页处理

```rust
pub fn handle_page_fault(va: VirtAddr, is_write: bool) -> bool {
    let proc = current_process();
    let mut mm = proc.memory_set_mut();
    
    // 查找对应的 VMA
    let area = match mm.find_area(va) {
        Some(a) => a,
        None => return false,  // 非法地址
    };
    
    // 检查权限
    if is_write && !area.perm.contains(MapPermission::W) {
        return false;
    }
    
    match area.map_type {
        MapType::Anonymous => {
            // 分配零页
            let frame = FRAME_ALLOCATOR.lock().alloc().expect("OOM");
            unsafe { core::ptr::write_bytes(phys_to_virt(frame) as *mut u8, 0, PAGE_SIZE); }
            mm.page_table.map(page_floor(va), frame, area.perm.into())?;
            true
        }
        MapType::File => {
            // 从文件读取
            let file = area.file.as_ref().unwrap();
            let offset = area.file_offset + (page_floor(va) - area.start).0;
            let frame = FRAME_ALLOCATOR.lock().alloc().expect("OOM");
            
            let buf = unsafe { 
                core::slice::from_raw_parts_mut(phys_to_virt(frame) as *mut u8, PAGE_SIZE) 
            };
            file.read_at(offset, buf).ok();
            
            mm.page_table.map(page_floor(va), frame, area.perm.into())?;
            true
        }
        _ => false,
    }
}
```

---

## 性能考虑

### 选择性采用的优化

1. **懒分配 (Lazy Allocation)**
   - brk 和 mmap 不立即分配物理页
   - 缺页时才实际分配
   - 减少内存浪费

2. **写时复制 (CoW)** - 可选
   - fork 时不复制页面，仅标记只读
   - 写入时才复制
   - **考虑：增加复杂度，初期可不实现**

### 不采用的优化

1. **Exception Fixup** (starry-mix)
   - 复杂度高，需要汇编实现
   - 初期使用传统的地址校验方式

2. **大页支持**
   - QEMU 测试环境不需要
   - 实现复杂度较高

---

## 测试计划

### 单元测试
- 页帧分配器：分配、回收、边界条件
- 页表：映射、取消映射、查询
- brk：扩展、收缩

### 集成测试
- oscomp 测试用例中的 mmap、brk 相关测试
