# RspinoOS 内核设计文档

> **RspinoOS** - A RISC-V 64-bit Macro Kernel for OSComp Competition
> 
> 版本: v0.1.0 | 目标平台: QEMU virt (RISC-V 64)

---

## 目录

- [第1章 绪论](#第1章-绪论)
- [第2章 内存管理](#第2章-内存管理)
- [第3章 进程管理](#第3章-进程管理)
- [第4章 文件系统](#第4章-文件系统)
- [第5章 信号处理](#第5章-信号处理)
- [第6章 进程通信](#第6章-进程通信)
- [第7章 系统调用参考](#第7章-系统调用参考)

---

# 第1章 绪论

## 1.1 开发环境

### 1.1.1 当前方案

| 组件 | 版本/配置 |
|------|-----------|
| **语言** | Rust (nightly-2024-02-03) |
| **目标** | riscv64gc-unknown-none-elf |
| **模拟器** | QEMU 7.0.0 (virt machine) |
| **SBI** | OpenSBI 1.0 (default) |
| **内存** | 128MB |
| **CPU** | 2 harts (SMP) |

### 1.1.2 选择理由

1. **Rust 语言**: 
   - 零成本抽象 + 内存安全，避免 C 语言常见的缓冲区溢出和空指针问题
   - 强大的类型系统和所有权机制
   - 大赛指定的 Rust 工具链版本

2. **OpenSBI**: 
   - RISC-V 标准 SBI 实现
   - 提供 M 模式服务（控制台、计时器、关机）
   - 无需自己实现 SBI 固件

### 1.1.3 主流内核对比

| 项目 | 语言 | 特点 |
|------|------|------|
| rCore-Tutorial | Rust | 教学型，模块化设计 |
| xv6-riscv | C | MIT 经典教学 OS |
| Linux | C | 生产级，功能完整 |
| zCore | Rust | 兼容 Zircon/Linux ABI |

### 1.1.4 改进方向

- [ ] 支持 DTB (Device Tree Blob) 解析，动态检测硬件
- [ ] 多核启动支持 (目前仅使用 hart 0)
- [ ] 支持更多 QEMU 设备

---

## 1.2 启动流程

启动序列:

1. **OpenSBI (M-mode, 0x80000000)**
   - 初始化 M 模式寄存器
   - 设置 PMP (Physical Memory Protection)
   - 跳转到 S-mode (0x80200000)

2. **_start (entry.S)**
   - 禁用中断 (csrw sie, zero)
   - 设置启动栈 (64KB)
   - 清零 BSS 段
   - 调用 rust_main(hart_id, dtb_addr)

3. **rust_main() - Kernel Initialization**
   - console::init() - SBI 控制台
   - logging::init() - 日志系统
   - mm::init() - 内存管理
   - hal::trap::init() - 陷入处理
   - hal::timer::init() - 定时器 (10ms 时间片)
   - drivers::init() - VirtIO 块设备
   - fs::init_fat32() - FAT32 文件系统
   - 加载并运行测试程序

---

## 1.3 特权级模式

RISC-V 特权级:

- **M-mode (Machine)**: OpenSBI
- **S-mode (Supervisor)**: RspinoOS Kernel
- **U-mode (User)**: 用户程序

模式切换:

| 切换方向 | 触发方式 | 处理 |
|----------|----------|------|
| U → S | ecall, 异常, 中断 | trap_entry() |
| S → U | sret | __restore() |
| S → M | ecall (SBI) | OpenSBI 处理 |

---

## 1.4 系统架构

```
╔═══════════════════════════════════════════════════════════════╗
║                    RspinoOS Architecture                      ║
╠═══════════════════════════════════════════════════════════════╣
║  User Space (U-mode)                                          ║
║  ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐             ║
║  │  brk    │ │  fork   │ │ execve  │ │  pipe   │ ...         ║
║  └────┬────┘ └────┬────┘ └────┬────┘ └────┬────┘             ║
║       └──────────────────────┼──────────────┘                 ║
║                              │ ecall                          ║
╠══════════════════════════════╪════════════════════════════════╣
║  Kernel Space (S-mode)       ▼                                ║
║  ┌────────────────────────────────────────────────────────┐   ║
║  │ System Call Layer (syscall/)                           │   ║
║  │ process.rs | fs.rs | mm.rs | misc.rs | signal.rs       │   ║
║  └────────────────────────────────────────────────────────┘   ║
║  ┌────────────────┐ ┌────────────────┐ ┌────────────────┐     ║
║  │ Task Manager   │ │ Memory (mm/)   │ │ File System    │     ║
║  │ (task/)        │ │                │ │ (fs/)          │     ║
║  │                │ │ PageTable Sv39 │ │ VFS + FAT32    │     ║
║  │ Process (PCB)  │ │ FrameAlloc     │ │ Pipe           │     ║
║  │ Scheduler RR   │ │ Heap Buddy     │ │ FdTable        │     ║
║  └────────────────┘ └────────────────┘ └────────────────┘     ║
║  ┌────────────────────────────────────────────────────────┐   ║
║  │ Hardware Abstraction (hal/)                            │   ║
║  │ Trap | Timer | SBI Interface                           │   ║
║  └────────────────────────────────────────────────────────┘   ║
║  ┌────────────────────────────────────────────────────────┐   ║
║  │ Device Drivers: VirtIO Block (MMIO)                    │   ║
║  └────────────────────────────────────────────────────────┘   ║
╠═══════════════════════════════════════════════════════════════╣
║  Hardware: CPU RV64GC | RAM 128MB | UART | VirtIO | PLIC      ║
╚═══════════════════════════════════════════════════════════════╝
```

### 算法和数据结构总表

| 组件 | 算法/数据结构 |
|------|---------------|
| PageTable | Sv39 三级页表, 递归遍历 |
| FrameAlloc | 栈式分配 (Vec<PhysAddr>) |
| Heap | 伙伴系统 (buddy_system_allocator) |
| Scheduler | Round-Robin (VecDeque) |
| Process (PCB) | Arc + Mutex, 树形父子关系 |
| FdTable | Vec<Option<FileDescriptor>> |
| Pipe | VecDeque 环形缓冲区 |
| FAT32 | rust-fatfs crate |

---


# 第2章 内存管理

## 2.1 物理内存

### 2.1.1 内存布局

```
0x00000000 ┌─────────────────────────┐
           │      保留区域           │
0x10001000 ├─────────────────────────┤
           │   VirtIO MMIO (8个)     │
0x30000000 ├─────────────────────────┤
           │   PCI ECAM              │
0x40000000 ├─────────────────────────┤
           │   PCI MMIO              │
0x80000000 ├─────────────────────────┤ ← DRAM 起始
           │   OpenSBI (260KB)       │
0x80200000 ├─────────────────────────┤ ← 内核起始
           │   .text (代码段)        │ RX
           ├─────────────────────────┤
           │   .rodata (只读数据)    │ R
           ├─────────────────────────┤
           │   .data (数据段)        │ RW
           ├─────────────────────────┤
           │   .bss (未初始化数据)   │ RW
           │   包含 boot_stack (64KB)│
           │   包含 HEAP_SPACE (8MB) │
           ├─────────────────────────┤ ← 内核结束
           │   可用物理内存          │
           │   (约 117 MB)           │
0x88000000 └─────────────────────────┘ ← DRAM 结束
```

### 2.1.2 FrameTracker (物理页帧)

**当前方案**: 简单的栈式分配器

```rust
pub struct FrameAllocator {
    free_frames: Vec<PhysAddr>,  // 空闲页帧栈
    start: PhysAddr,             // 内存区域起始
    end: PhysAddr,               // 内存区域结束
    allocated: usize,            // 已分配数量
}
```

**分配策略**:
- 初始化时将所有页帧按逆序压入栈中
- 分配: `pop()` 从栈顶取出页帧 O(1)
- 释放: `push()` 将页帧压回栈顶 O(1)

**选择理由**:
1. 实现简单，易于调试
2. 对于小型系统足够高效
3. 无外部碎片（所有分配都是 4KB 页帧）

**主流方案对比**:

| 方案 | 优点 | 缺点 |
|------|------|------|
| 栈式分配 (我们) | O(1) 分配/释放 | 无法分配连续页 |
| 位图 | 支持连续分配 | O(n) 查找 |
| 伙伴系统 | 高效连续分配 | 实现复杂 |
| 链表 | 灵活 | O(n) 最坏情况 |

**改进方向**:
- [ ] 支持连续多页分配 (用于 DMA)
- [ ] 实现引用计数（用于 COW fork）
- [ ] 添加页帧使用统计

---

## 2.2 内存分配

### 2.2.1 Buddy System (伙伴系统)

**当前方案**: 使用 `buddy_system_allocator` crate

```rust
const HEAP_SIZE: usize = 8 * 1024 * 1024;  // 8 MB
static mut HEAP_SPACE: [u8; HEAP_SIZE] = [0; HEAP_SIZE];

#[global_allocator]
static HEAP_ALLOCATOR: LockedHeap<32> = LockedHeap::empty();

pub fn init_heap() {
    unsafe {
        HEAP_ALLOCATOR.lock().init(
            HEAP_SPACE.as_ptr() as usize, 
            HEAP_SIZE
        );
    }
}
```

**伙伴系统原理**:
```
初始: 一个 8MB 块

分配 64KB:
8MB → 4MB + 4MB
      4MB → 2MB + 2MB
            2MB → 1MB + 1MB
                  1MB → 512KB + 512KB
                        512KB → 256KB + 256KB
                                256KB → 128KB + 128KB
                                        128KB → 64KB + 64KB
                                                ↓
                                            [分配给用户]

释放时: 如果伙伴块也空闲，则合并
```

**选择理由**:
1. Rust 标准内存分配器的常用后端
2. 避免外部碎片
3. O(log n) 分配/释放

**主流方案对比**:

| 分配器 | 使用场景 |
|--------|----------|
| buddy_system_allocator | rCore, 通用 Rust OS |
| linked_list_allocator | 简单场景 |
| mimalloc | 高性能多线程 |
| TLSF | 实时系统 |

### 2.2.2 Slab Allocator (小对象分配)

**当前状态**: 未实现

**设计思路** (未来改进):
- 为固定大小对象（如 PCB、页表项）预分配缓存
- 减少伙伴系统的分配压力
- 提高小对象分配效率

---

## 2.3 虚拟内存管理

### 2.3.1 分页机制 (PageTable, SV39)

**当前方案**: Sv39 三级页表

```
虚拟地址 (39位):
┌─────────┬─────────┬─────────┬──────────────┐
│ VPN[2]  │ VPN[1]  │ VPN[0]  │   Offset     │
│  9 bits │  9 bits │  9 bits │   12 bits    │
└─────────┴─────────┴─────────┴──────────────┘
    ↓          ↓          ↓
  L2 页表   L1 页表   L0 页表   页内偏移

页表项 (64位):
┌────────────────────────────────┬─────────────────┐
│           PPN (44 bits)        │  RSW │ DAGUXWRV │
└────────────────────────────────┴─────────────────┘
                                         ↑
                                    标志位
```

**页表项标志**:
```rust
pub struct PTEFlags: u64 {
    const V = 1 << 0;  // Valid
    const R = 1 << 1;  // Readable
    const W = 1 << 2;  // Writable
    const X = 1 << 3;  // Executable
    const U = 1 << 4;  // User accessible
    const G = 1 << 5;  // Global
    const A = 1 << 6;  // Accessed
    const D = 1 << 7;  // Dirty
}
```

**核心实现**:

```rust
pub struct RootPageTable {
    root: PhysAddr,  // 根页表物理地址
}

impl RootPageTable {
    // 映射虚拟地址到物理地址
    pub fn map(&mut self, va: VirtAddr, pa: PhysAddr, flags: PTEFlags) 
        -> Result<(), MapError>;
    
    // 取消映射
    pub fn unmap(&mut self, va: VirtAddr) -> Result<PhysAddr, UnmapError>;
    
    // 地址转换
    pub fn translate(&self, va: VirtAddr) -> Option<PhysAddr>;
    
    // 为 fork 克隆页表
    pub fn clone_from(&self) -> Option<Self>;
}
```

**选择理由**:
1. RISC-V 标准分页方案
2. 512GB 虚拟地址空间足够使用
3. 与 Linux 兼容

**主流方案对比**:

| 方案 | 虚拟地址位数 | 页大小 | 级数 |
|------|-------------|--------|------|
| Sv39 (我们) | 39 | 4KB | 3 |
| Sv48 | 48 | 4KB | 4 |
| Sv57 | 57 | 4KB | 5 |
| x86-64 | 48 | 4KB | 4 |

### 2.3.2 动态内存映射 (MemorySet, MapArea)

**当前方案**: 在 `Process` 中直接管理

```rust
pub struct ProcessMemory {
    pub page_table: Option<RootPageTable>,
    pub brk: VirtAddr,           // 堆顶
    pub brk_start: VirtAddr,     // 堆起始
    pub user_stack_top: VirtAddr, // 栈顶
}
```

**地址空间布局** (用户进程):
```
0x00000000 ┌─────────────────────────┐
           │   ELF 代码段 (.text)    │ RX | U
           ├─────────────────────────┤
           │   ELF 数据段 (.data)    │ RW | U
           ├─────────────────────────┤
           │   ELF BSS 段 (.bss)     │ RW | U
           ├─────────────────────────┤
brk_start →│   堆区 (动态增长 ↓)     │ RW | U
           │         ...             │
brk       →├─────────────────────────┤
           │       (空闲区)          │
           ├─────────────────────────┤
           │   mmap 区域             │ 按需
           ├─────────────────────────┤
           │       (空闲区)          │
           ├─────────────────────────┤
stack_top →│   用户栈 (↑ 向下增长)   │ RW | U
           │   (16KB, 4 pages)       │
           ├─────────────────────────┤
0x80000000 │   内核映射 (恒等映射)   │ RW (无 U)
           └─────────────────────────┘
```

**改进方向**:
- [ ] 实现 MapArea 抽象，统一管理不同区域
- [ ] 支持 lazy allocation (延迟分配)
- [ ] 添加地址空间布局随机化 (ASLR)

### 2.3.3 缺页异常处理 (Page Fault Handler)

**当前方案**: 简单终止进程

```rust
Trap::Exception(Exception::LoadPageFault) |
Trap::Exception(Exception::StorePageFault) |
Trap::Exception(Exception::InstructionPageFault) => {
    log::error!("Page fault at {:#x}, accessing {:#x}", sepc, stval);
    crate::task::exit_current(-1);
}
```

**改进方向**:
- [ ] 实现 COW (Copy-on-Write) fork
- [ ] 实现 demand paging (按需分页)
- [ ] 实现栈自动增长

---


# 第3章 进程管理

## 3.1 架构设计

### 3.1.1 进程控制块 (PCB)

**当前方案**: `Arc<Process>` + 细粒度锁

```rust
pub struct Process {
    // 不可变字段
    pid: Pid,
    
    // 可变字段 (使用各自的锁)
    parent: RwLock<Option<Weak<Process>>>,
    children: Mutex<Vec<Arc<Process>>>,
    state: AtomicU32,
    exit_code: AtomicI32,
    cwd: Mutex<String>,
    
    // 执行相关
    pub kstack: KernelStack,           // 内核栈 (64KB)
    pub task_cx: Mutex<TaskContext>,   // 内核上下文
    pub context: Mutex<TrapContext>,   // 陷入上下文
    
    // 资源
    pub memory: Mutex<ProcessMemory>,  // 地址空间
    pub fd_table: Mutex<FdTable>,      // 文件描述符表
}
```

**设计理由**:
1. `Arc<Process>` 允许多处引用同一进程
2. 细粒度锁减少锁竞争
3. `AtomicU32/I32` 用于状态和退出码，避免锁开销
4. `Weak<Process>` 避免父子循环引用

**主流方案对比**:

| 项目 | 方案 | 特点 |
|------|------|------|
| RspinoOS | Arc + Mutex | 灵活，多处引用 |
| rCore | TaskControlBlock + UPSafeCell | 单锁，简单 |
| Linux | task_struct + spinlock | C 风格，复杂 |

### 3.1.2 进程状态 (Ready, Running, Blocked, Zombie)

```rust
pub enum ProcessState {
    Ready = 0,    // 就绪，在就绪队列中
    Running = 1,  // 运行中
    Blocked = 2,  // 阻塞，等待事件
    Zombie = 3,   // 僵尸，等待父进程回收
}
```

**状态转换图**:
```
        ┌─────────────────────────────────────┐
        │                                     │
        ▼                                     │
    ┌───────┐   pick_next()   ┌─────────┐     │
    │ Ready │ ───────────────▶│ Running │     │
    └───────┘                 └─────────┘     │
        ▲                          │          │
        │                          │          │
        │ unblock()                │          │
        │ (wake up)                │ yield/   │
        │                          │ timer    │
    ┌───────┐                      │          │
    │Blocked│◀─ block_current() ───┤          │
    └───────┘                      │          │
                                   │          │
                    exit_current() │          │
                                   ▼          │
                              ┌────────┐      │
                              │ Zombie │──────┘
                              └────────┘  wait() 回收
```

### 3.1.3 调度策略 (Round-Robin)

**当前方案**: 简单轮转调度

```rust
pub struct Scheduler {
    ready_queue: VecDeque<Arc<Process>>,
    pub blocked_list: Vec<Arc<Process>>,
}

impl Scheduler {
    // 从队尾添加
    pub fn add(&mut self, proc: Arc<Process>) {
        self.ready_queue.push_back(proc);
    }
    
    // 从队首取出
    pub fn pick_next(&mut self) -> Option<Arc<Process>> {
        self.ready_queue.pop_front()
    }
}
```

**时间片**: 10ms (通过定时器中断实现)

**选择理由**:
1. 实现简单，公平
2. 对于测试用例足够
3. 无需优先级管理

**主流方案对比**:

| 调度算法 | 复杂度 | 特点 |
|----------|--------|------|
| Round-Robin (我们) | O(1) | 公平，简单 |
| Priority Queue | O(log n) | 支持优先级 |
| CFS (Linux) | O(log n) | 完全公平，红黑树 |
| MLFQ | O(1) | 多级反馈队列 |

**改进方向**:
- [ ] 实现优先级调度
- [ ] 实现多级反馈队列
- [ ] 支持 nice 值调整

### 3.1.4 上下文 (TrapContext, TaskContext)

**TrapContext (陷入上下文)** - 保存用户态寄存器:

```rust
pub struct TrapContext {
    pub regs: [usize; 32],      // x0-x31
    pub sstatus: usize,         // 状态寄存器
    pub sepc: usize,            // 异常程序计数器
    pub kernel_satp: usize,     // 内核页表
    pub kernel_sp: usize,       // 内核栈指针
    pub trap_handler: usize,    // 陷入处理函数
}
```

**TaskContext (任务上下文)** - 保存内核态寄存器:

```rust
pub struct TaskContext {
    ra: usize,                  // 返回地址
    sp: usize,                  // 栈指针
    s: [usize; 12],             // s0-s11 被调用者保存
}
```

**上下文切换流程**:
```
用户态 (进程 A)
    │ ecall/中断
    ▼
__alltraps (保存 TrapContext)
    │
    ▼
trap_entry()
    │ 处理系统调用/中断
    ▼
schedule() → __switch()
    │
    │ 保存 A 的 TaskContext
    │ 恢复 B 的 TaskContext
    ▼
trap_return()
    │
    ▼
__restore (恢复 TrapContext)
    │
    ▼
用户态 (进程 B)
```

### 3.1.5 资源对象 (Resource Management)

**文件描述符表**:
```rust
pub struct FdTable {
    fds: Vec<Option<FileDescriptor>>,
}

pub struct FileDescriptor {
    pub file: Arc<dyn File>,
    pub flags: OpenFlags,
}
```

**内核栈**:
```rust
pub struct KernelStack {
    data: Vec<u8>,  // 64KB
}
```

### 3.1.6 扩展功能 (Extended Features)

| 功能 | 状态 | 说明 |
|------|------|------|
| 多进程 | ✅ | fork/exec/wait |
| 进程树 | ✅ | 父子关系 |
| 僵尸回收 | ✅ | wait 清理 |
| 工作目录 | ✅ | chdir/getcwd |
| 线程 | ❌ | 未实现 |
| 进程组 | ❌ | 未实现 |

---

## 3.2 关键实现

### 3.2.1 fork 实现

**当前方案**: 完整拷贝

```rust
pub fn fork(self: &Arc<Self>, parent_ctx: &TrapContext) -> Option<Arc<Self>> {
    let pid = alloc_pid();
    let new_proc = Process::new(pid);
    
    // 1. 克隆地址空间 (深拷贝用户页)
    if let Some(ref pt) = parent_memory.page_table {
        child_memory.page_table = pt.clone_from();
    }
    
    // 2. 克隆 TrapContext
    *child_ctx = parent_ctx.clone();
    child_ctx.set_return_value(0);  // 子进程返回 0
    
    // 3. 建立父子关系
    new_proc.set_parent(Arc::downgrade(self));
    self.add_child(new_proc.clone());
    
    // 4. 克隆文件描述符表
    *child_fds = parent_fds.clone_for_fork();
    
    Some(new_proc)
}
```

**页表克隆** (clone_from):
- 用户页 (U 标志): 深拷贝数据
- 内核页: 共享映射

**改进方向**:
- [ ] 实现 COW (Copy-on-Write)
  - 映射时标记为只读
  - 写时触发缺页异常
  - 异常处理中拷贝页面

### 3.2.2 exec 实现 (ELF Loader)

```rust
pub fn exec(&self, elf_data: &[u8]) -> bool {
    // 1. 解析 ELF
    let elf_info = parse_elf(elf_data)?;
    
    // 2. 创建新页表
    let mut page_table = RootPageTable::new()?;
    
    // 3. 映射内核空间 (恒等映射)
    map_identity(&mut page_table, kernel_sections);
    
    // 4. 加载 ELF 段
    for segment in &elf_info.segments {
        // 分配物理页
        // 拷贝段数据
        // 映射到虚拟地址
    }
    
    // 5. 分配用户栈 (16KB)
    for vpn in stack_range {
        let frame = alloc_frame()?;
        page_table.map(vpn, frame, U | RW)?;
    }
    
    // 6. 更新 TrapContext
    context.sepc = elf_info.entry;
    context.set_sp(stack_top - 16);
    
    true
}
```

**ELF 解析** (xmas-elf crate):
- 读取 ELF header
- 遍历 program headers
- 加载 PT_LOAD 段

### 3.2.3 wait/exit 实现 (Zombie Collection)

**exit_current**:
```rust
pub fn exit_current(exit_code: i32) -> ! {
    let task = current().unwrap();
    
    // 1. 设置退出码和状态
    task.set_exit_code(exit_code);
    task.set_state(ProcessState::Zombie);
    
    // 2. 唤醒父进程
    if let Some(parent) = task.parent() {
        add_process_priority(parent);
    }
    
    // 3. 切换到内核页表
    satp::write(KERNEL_SATP);
    
    // 4. 释放地址空间
    memory.page_table = None;
    
    // 5. 切换到下一个进程
    schedule(task_cx_ptr);
    
    unreachable!()
}
```

**sys_wait4**:
```rust
pub fn sys_wait4(pid: i32, status: usize, _options: i32) -> isize {
    loop {
        // 查找僵尸子进程
        if let Some(child) = proc.find_zombie_child(pid) {
            // 写入退出状态
            if status != 0 {
                *(status as *mut i32) = child.exit_code() << 8;
            }
            // 移除子进程
            proc.remove_child(child.pid());
            return child.pid().0 as isize;
        }
        
        if !proc.has_children() {
            return -ECHILD;  // 无子进程
        }
        
        // 阻塞等待
        yield_now();
    }
}
```

### 3.2.4 进程同步 (Mutex, Semaphore)

**当前状态**: 未实现用户态同步原语

**改进方向**:
- [ ] futex 系统调用
- [ ] 用户态互斥锁
- [ ] 条件变量

---

## 3.3 系统调用

### 3.3.1 进程相关

| 系统调用 | 编号 | 实现状态 |
|----------|------|----------|
| sys_exit | 93 | ✅ |
| sys_exit_group | 94 | ✅ |
| sys_getpid | 172 | ✅ |
| sys_getppid | 173 | ✅ |
| sys_gettid | 178 | ✅ |
| sys_clone | 220 | ✅ (fork) |
| sys_execve | 221 | ✅ |
| sys_wait4 | 260 | ✅ |
| sys_sched_yield | 124 | ✅ |
| sys_set_tid_address | 96 | ✅ |

### 3.3.2 内存相关

| 系统调用 | 编号 | 实现状态 |
|----------|------|----------|
| sys_brk | 214 | ✅ |
| sys_mmap | 222 | ✅ |
| sys_munmap | 215 | ✅ |
| sys_mprotect | 226 | ⚠️ (stub) |
| sys_mremap | 216 | ❌ |

### 3.3.3 时间相关

| 系统调用 | 编号 | 实现状态 |
|----------|------|----------|
| sys_gettimeofday | 169 | ✅ |
| sys_clock_gettime | 113 | ✅ |
| sys_nanosleep | 101 | ✅ |
| sys_times | 153 | ✅ |

---

## 3.4 常用外设

### 3.4.1 VirtIO Block (MMIO)

**当前方案**: 使用 `virtio-drivers` crate

```rust
// MMIO 地址范围
const VIRTIO_MMIO_BASE: usize = 0x10001000;
const VIRTIO_MMIO_SIZE: usize = 0x1000;

// 初始化
let transport = MmioTransport::new(header)?;
let blk = VirtIOBlk::new(transport)?;
```

**特性**:
- 只读操作 (用于加载文件系统)
- 单线程访问
- 无 DMA (直接物理地址)

**改进方向**:
- [ ] 支持写操作
- [ ] 实现异步 I/O
- [ ] 添加缓存层

---


# 第4章 文件系统

## 4.1 总体架构 (VFS Layer)

**当前方案**: 简化的 VFS 抽象

```rust
/// 文件 trait - 所有文件类型的统一接口
pub trait File: Send + Sync {
    fn read(&self, buf: &mut [u8]) -> Result<usize, SysError>;
    fn write(&self, buf: &[u8]) -> Result<usize, SysError>;
    fn stat(&self) -> Result<FileStat, SysError>;
    fn seek(&self, offset: i64, whence: i32) -> Result<usize, SysError>;
    fn readdir(&self) -> Result<Vec<(String, FileType, u64)>, SysError>;
    fn readable(&self) -> bool;
    fn writable(&self) -> bool;
    fn file_type(&self) -> FileType;
    fn on_clone(&self);  // fork/dup 时调用
}
```

**文件类型**:
```rust
pub enum FileType {
    Regular,      // 普通文件
    Directory,    // 目录
    CharDevice,   // 字符设备 (stdin, stdout, stderr)
    BlockDevice,  // 块设备
    Fifo,         // 管道
    Symlink,      // 符号链接
    Socket,       // 套接字
}
```

**层次结构**:
```
┌─────────────────────────────────────────────────────┐
│              System Call Layer                      │
│  sys_open, sys_read, sys_write, sys_close, ...      │
└─────────────────────────────────────────────────────┘
                         │
                         ▼
┌─────────────────────────────────────────────────────┐
│                 VFS Layer (vfs.rs)                  │
│  File trait, FileStat, OpenFlags                    │
└─────────────────────────────────────────────────────┘
                         │
          ┌──────────────┼──────────────┐
          ▼              ▼              ▼
     ┌─────────┐   ┌─────────┐   ┌─────────┐
     │  FAT32  │   │  Stdio  │   │  Pipe   │
     │ (disk)  │   │ (console)│   │ (IPC)   │
     └─────────┘   └─────────┘   └─────────┘
          │
          ▼
     ┌─────────┐
     │ VirtIO  │
     │  Block  │
     └─────────┘
```

**选择理由**:
1. 统一的文件接口简化系统调用实现
2. 易于添加新的文件系统类型
3. 与 Unix 设计理念一致 ("一切皆文件")

**主流方案对比**:

| 项目 | VFS 设计 |
|------|----------|
| RspinoOS | 简化 trait | 
| Linux | 复杂的 inode + dentry + file |
| rCore | easy-fs + VFS trait |
| xv6 | 简单的 inode 层 |

---

## 4.2 磁盘布局

**当前方案**: FAT32 文件系统

```
SD Card (1GB):
┌────────────────────────────────────────────────────────────┐
│                    FAT32 Filesystem                        │
├──────────────┬──────────────┬──────────────────────────────┤
│ Boot Sector  │  FAT Tables  │       Data Area              │
│   (512B)     │   (2 copies) │  (Files and Directories)     │
├──────────────┼──────────────┼──────────────────────────────┤
│              │              │                              │
│  BPB 参数    │  簇链表      │  brk, fork, execve, ...      │
│  FAT 类型    │              │  (测试程序 ELF 文件)         │
│              │              │                              │
└──────────────┴──────────────┴──────────────────────────────┘
```

**FAT32 特点**:
- 簇大小: 4KB (典型)
- 最大文件: 4GB - 1
- 最大卷: 2TB (4KB 簇)

**选择理由**:
1. 大赛 SD 卡镜像使用 FAT32
2. 实现简单，有现成的 Rust 库
3. 无需日志/事务支持

---

## 4.3 数据结构

### 4.3.1 FileStat

```rust
#[repr(C)]
pub struct FileStat {
    pub st_dev: u64,        // 设备 ID
    pub st_ino: u64,        // Inode 号
    pub st_mode: u32,       // 文件模式
    pub st_nlink: u32,      // 硬链接数
    pub st_uid: u32,        // 用户 ID
    pub st_gid: u32,        // 组 ID
    pub st_rdev: u64,       // 设备 ID (特殊文件)
    __pad: u64,
    pub st_size: i64,       // 文件大小
    pub st_blksize: i32,    // 块大小
    __pad2: i32,
    pub st_blocks: i64,     // 块数
    pub st_atime_sec: i64,  // 访问时间
    pub st_atime_nsec: i64,
    pub st_mtime_sec: i64,  // 修改时间
    pub st_mtime_nsec: i64,
    pub st_ctime_sec: i64,  // 状态改变时间
    pub st_ctime_nsec: i64,
}
```

### 4.3.2 目录项

```rust
#[repr(C)]
pub struct DirEntry {
    pub d_ino: u64,     // Inode
    pub d_off: i64,     // 偏移
    pub d_reclen: u16,  // 记录长度
    pub d_type: u8,     // 文件类型
    // d_name[] 紧随其后
}
```

### 4.3.3 打开标志

```rust
pub struct OpenFlags: u32 {
    const O_RDONLY = 0;
    const O_WRONLY = 1;
    const O_RDWR = 2;
    const O_CREAT = 0o100;
    const O_EXCL = 0o200;
    const O_TRUNC = 0o1000;
    const O_APPEND = 0o2000;
    const O_DIRECTORY = 0o200000;
    const O_CLOEXEC = 0o2000000;
}
```

---

## 4.4 目录与路径管理

### 4.4.1 open / close

**sys_openat**:
```rust
pub fn sys_openat(dirfd: i32, pathname: usize, flags: u32, mode: u32) -> isize {
    let path = read_cstring(pathname);
    let flags_val = OpenFlags::from_bits_truncate(flags);
    
    match fat32::open_file(&path, flags_val) {
        Ok(file) => {
            let fd = fd_table.alloc(FileDescriptor::new(file))?;
            fd as isize
        },
        Err(e) => -(e.code() as isize)
    }
}
```

**sys_close**:
```rust
pub fn sys_close(fd: usize) -> isize {
    if fd_table.close(fd) {
        0
    } else {
        -EBADF
    }
}
```

### 4.4.2 文件描述符表

```rust
pub struct FdTable {
    fds: Vec<Option<FileDescriptor>>,
}

impl FdTable {
    // 标准流: 0=stdin, 1=stdout, 2=stderr
    pub fn with_stdio(stdin: Arc<dyn File>, 
                      stdout: Arc<dyn File>, 
                      stderr: Arc<dyn File>) -> Self;
    
    // 分配新 fd
    pub fn alloc(&mut self, fd: FileDescriptor) -> Option<usize>;
    
    // 关闭 fd
    pub fn close(&mut self, fd: usize) -> bool;
    
    // 获取 fd
    pub fn get(&self, fd: usize) -> Option<&FileDescriptor>;
    
    // dup
    pub fn dup(&mut self, oldfd: usize) -> Option<usize>;
    
    // dup2
    pub fn dup2(&mut self, oldfd: usize, newfd: usize) -> Option<usize>;
    
    // fork 时克隆
    pub fn clone_for_fork(&self) -> Self;
}
```

---

## 4.5 文件系统相关系统调用

| 系统调用 | 编号 | 实现状态 |
|----------|------|----------|
| sys_getcwd | 17 | ✅ |
| sys_dup | 23 | ✅ |
| sys_dup3 | 24 | ✅ |
| sys_mkdirat | 34 | ✅ |
| sys_unlinkat | 35 | ✅ |
| sys_linkat | 37 | ⚠️ (stub) |
| sys_umount2 | 39 | ✅ |
| sys_mount | 40 | ✅ |
| sys_chdir | 49 | ✅ |
| sys_openat | 56 | ✅ |
| sys_close | 57 | ✅ |
| sys_pipe2 | 59 | ✅ |
| sys_getdents64 | 61 | ✅ |
| sys_lseek | 62 | ⚠️ (stub) |
| sys_read | 63 | ✅ |
| sys_write | 64 | ✅ |
| sys_fstat | 80 | ✅ |
| sys_fcntl | 25 | ⚠️ (stub) |
| sys_ioctl | 29 | ⚠️ (stub) |

---


# 第5章 信号处理

## 5.1 信号定义 (Signal Definitions)

**当前方案**: 基本信号定义

```rust
pub struct Signal(pub u8);

// 常用信号
pub const SIGHUP: Signal = Signal(1);    // 挂断
pub const SIGINT: Signal = Signal(2);    // 中断 (Ctrl+C)
pub const SIGQUIT: Signal = Signal(3);   // 退出 (Ctrl+\)
pub const SIGILL: Signal = Signal(4);    // 非法指令
pub const SIGABRT: Signal = Signal(6);   // 中止
pub const SIGFPE: Signal = Signal(8);    // 浮点异常
pub const SIGKILL: Signal = Signal(9);   // 强制终止 (不可捕获)
pub const SIGSEGV: Signal = Signal(11);  // 段错误
pub const SIGPIPE: Signal = Signal(13);  // 管道断开
pub const SIGALRM: Signal = Signal(14);  // 闹钟
pub const SIGTERM: Signal = Signal(15);  // 终止
pub const SIGCHLD: Signal = Signal(17);  // 子进程状态改变
pub const SIGCONT: Signal = Signal(18);  // 继续
pub const SIGSTOP: Signal = Signal(19);  // 停止 (不可捕获)
pub const SIGTSTP: Signal = Signal(20);  // 终端停止 (Ctrl+Z)
```

**信号集**:
```rust
#[repr(C)]
pub struct SigSet(pub u64);  // 64 位位掩码

impl SigSet {
    pub fn empty() -> Self;
    pub fn add(&mut self, sig: Signal);
    pub fn remove(&mut self, sig: Signal);
    pub fn contains(&self, sig: Signal) -> bool;
}
```

---

## 5.2 信号注册 (SigAction)

### 5.2.1 信号动作结构

```rust
#[repr(C)]
pub struct SigAction {
    pub sa_handler: usize,   // 处理函数地址 (SIG_DFL=0, SIG_IGN=1)
    pub sa_flags: u64,       // 标志
    pub sa_restorer: usize,  // 恢复函数
    pub sa_mask: SigSet,     // 执行时阻塞的信号
}

pub const SIG_DFL: usize = 0;  // 默认处理
pub const SIG_IGN: usize = 1;  // 忽略
```

### 5.2.2 sys_rt_sigaction

```rust
pub fn sys_rt_sigaction(
    sig: i32,
    act: usize,
    oldact: usize,
    sigsetsize: usize,
) -> isize {
    if sigsetsize != 8 {
        return -EINVAL;
    }
    
    // SIGKILL 和 SIGSTOP 不可捕获
    if signal == SIGKILL || signal == SIGSTOP {
        return -EINVAL;
    }
    
    // 返回旧动作
    if oldact != 0 {
        *(oldact as *mut SigAction) = current_action;
    }
    
    // 设置新动作
    if act != 0 {
        let new_act = *(act as *const SigAction);
        // TODO: 存储信号处理函数
    }
    
    0
}
```

### 5.2.3 信号掩码 (Signal Mask)

```rust
pub const SIG_BLOCK: i32 = 0;    // 添加到掩码
pub const SIG_UNBLOCK: i32 = 1;  // 从掩码移除
pub const SIG_SETMASK: i32 = 2;  // 设置掩码

pub fn sys_rt_sigprocmask(
    how: i32,
    set: usize,
    oldset: usize,
    sigsetsize: usize,
) -> isize {
    // 返回旧掩码
    if oldset != 0 {
        *(oldset as *mut SigSet) = current_mask;
    }
    
    // 更新掩码
    if set != 0 {
        let new_set = *(set as *const SigSet);
        match how {
            SIG_BLOCK => current_mask |= new_set,
            SIG_UNBLOCK => current_mask &= !new_set,
            SIG_SETMASK => current_mask = new_set,
            _ => return -EINVAL,
        }
    }
    
    0
}
```

### 5.2.4 信号处理栈 (Signal Stack)

**当前状态**: 未实现

**设计思路**:
```rust
pub fn sys_sigaltstack(ss: usize, old_ss: usize) -> isize {
    // 获取/设置备用信号栈
    // 用于在栈溢出时仍能处理信号
    0  // stub
}
```

---

## 5.3 信号发送与处理 (Kill, SigReturn)

### 5.3.1 sys_kill

```rust
pub fn sys_kill(pid: i32, sig: i32) -> isize {
    // sig == 0: 仅检查进程是否存在
    if sig == 0 {
        return if process_exists(pid) { 0 } else { -ESRCH };
    }
    
    // TODO: 向目标进程发送信号
    0
}
```

### 5.3.2 sys_rt_sigreturn

```rust
pub fn sys_rt_sigreturn() -> isize {
    // 从信号处理函数返回
    // 恢复被信号中断的上下文
    // TODO: 从信号栈恢复寄存器
    0
}
```

---

## 5.4 信号相关系统调用

| 系统调用 | 编号 | 实现状态 |
|----------|------|----------|
| sys_kill | 129 | ⚠️ (stub) |
| sys_rt_sigaction | 134 | ✅ |
| sys_rt_sigprocmask | 135 | ✅ |
| sys_rt_sigreturn | 139 | ⚠️ (stub) |
| sys_sigaltstack | - | ❌ |

---

## 5.5 改进方向

1. **完整信号处理**:
   - [ ] 维护每进程信号队列
   - [ ] 实现信号处理函数调用
   - [ ] 支持 SA_RESTART 标志

2. **异步信号安全**:
   - [ ] 正确处理信号中的系统调用中断
   - [ ] 实现可重入的信号处理

3. **实时信号**:
   - [ ] 支持 SIGRTMIN ~ SIGRTMAX
   - [ ] 信号排队

---


# 第6章 进程通信

## 6.1 管道 (Pipe / RingBuffer)

### 6.1.1 当前方案

**数据结构**:
```rust
const PIPE_BUF_SIZE: usize = 4096;  // 4KB 缓冲区

struct PipeBuffer {
    buffer: VecDeque<u8>,    // 环形缓冲区
    write_count: usize,      // 写端数量
    read_count: usize,       // 读端数量
}

struct PipeState {
    inner: Mutex<PipeBuffer>,
}

struct PipeReader { state: Arc<PipeState> }
struct PipeWriter { state: Arc<PipeState> }
```

### 6.1.2 实现细节

**创建管道**:
```rust
pub fn sys_pipe2(pipefd: usize, flags: u32) -> isize {
    let (read_end, write_end) = create_pipe();
    
    let read_fd = fd_table.alloc(FileDescriptor::new(read_end))?;
    let write_fd = fd_table.alloc(FileDescriptor::new(write_end))?;
    
    // 写入用户空间
    let fds = pipefd as *mut i32;
    *fds = read_fd as i32;
    *fds.add(1) = write_fd as i32;
    
    0
}

fn create_pipe() -> (Arc<dyn File>, Arc<dyn File>) {
    let state = Arc::new(PipeState {
        inner: Mutex::new(PipeBuffer::new()),
    });
    
    (
        Arc::new(PipeReader { state: state.clone() }),
        Arc::new(PipeWriter { state }),
    )
}
```

**读操作** (PipeReader):
```rust
fn read(&self, buf: &mut [u8]) -> Result<usize, SysError> {
    loop {
        let mut inner = self.state.inner.lock();
        
        if !inner.buffer.is_empty() {
            // 有数据，读取
            let mut count = 0;
            for byte in buf.iter_mut() {
                if let Some(b) = inner.buffer.pop_front() {
                    *byte = b;
                    count += 1;
                } else {
                    break;
                }
            }
            return Ok(count);
        }
        
        if inner.write_count == 0 {
            return Ok(0);  // EOF - 所有写端已关闭
        }
        
        drop(inner);
        yield_now();  // 阻塞等待数据
    }
}
```

**写操作** (PipeWriter):
```rust
fn write(&self, buf: &[u8]) -> Result<usize, SysError> {
    let mut inner = self.state.inner.lock();
    
    if inner.read_count == 0 {
        return Err(SysError::EPIPE);  // 断开的管道
    }
    
    let space = PIPE_BUF_SIZE - inner.buffer.len();
    let to_write = buf.len().min(space);
    
    for &byte in &buf[..to_write] {
        inner.buffer.push_back(byte);
    }
    
    Ok(to_write)
}
```

**引用计数** (fork/dup 支持):
```rust
impl File for PipeReader {
    fn on_clone(&self) {
        let mut inner = self.state.inner.lock();
        inner.read_count += 1;
    }
}

impl Drop for PipeReader {
    fn drop(&mut self) {
        let mut inner = self.state.inner.lock();
        inner.read_count = inner.read_count.saturating_sub(1);
    }
}
```

### 6.1.3 选择理由

1. **VecDeque**: 高效的双端队列，O(1) 插入/删除
2. **Arc + Mutex**: 线程安全，支持多进程访问
3. **引用计数**: 正确处理 fork 后的管道共享

### 6.1.4 主流方案对比

| 方案 | 优点 | 缺点 |
|------|------|------|
| VecDeque (我们) | 简单高效 | 非阻塞 I/O 复杂 |
| 固定数组 + 索引 | 无分配开销 | 大小固定 |
| 链表 | 动态大小 | 缓存不友好 |

### 6.1.5 改进方向

- [ ] 实现真正的阻塞 I/O (不是 yield 轮询)
- [ ] 支持非阻塞模式 (O_NONBLOCK)
- [ ] 添加 poll/select 支持
- [ ] 原子写保证 (小于 PIPE_BUF 的写入)

---

## 6.2 共享内存 (Shared Memory)

### 6.2.1 当前状态

**未实现**

### 6.2.2 设计思路

```rust
// POSIX 共享内存
pub fn sys_shm_open(name: usize, flags: i32, mode: u32) -> isize;
pub fn sys_shm_unlink(name: usize) -> isize;

// 或通过 mmap 共享
pub fn sys_mmap(addr: usize, len: usize, prot: u32, 
                flags: u32, fd: i32, offset: usize) -> isize {
    if flags & MAP_SHARED != 0 {
        // 共享映射
        // 多个进程映射同一物理页
    }
}
```

### 6.2.3 改进方向

- [ ] 实现 mmap MAP_SHARED 标志
- [ ] 添加共享内存区域管理
- [ ] 支持 shm_open/shm_unlink

---

## 6.3 其他 IPC 机制

### 6.3.1 待实现

| 机制 | 状态 | 说明 |
|------|------|------|
| 管道 (pipe) | ✅ | 已实现 |
| 命名管道 (FIFO) | ❌ | 需要文件系统支持 |
| 消息队列 | ❌ | POSIX 消息队列 |
| 信号量 | ❌ | POSIX 信号量 |
| 共享内存 | ❌ | mmap MAP_SHARED |
| Unix 域套接字 | ❌ | 本地 socket |

---


# 第7章 系统调用参考

## 7.1 完整系统调用列表

根据大赛要求，以下是所有需要实现的系统调用：

### 7.1.1 进程管理

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| exit | 93 | void exit(int status) | DONE |
| exit_group | 94 | void exit_group(int status) | DONE |
| getpid | 172 | pid_t getpid(void) | DONE |
| getppid | 173 | pid_t getppid(void) | DONE |
| gettid | 178 | pid_t gettid(void) | DONE |
| clone | 220 | pid_t clone(...) | DONE (fork) |
| execve | 221 | int execve(path, argv, envp) | DONE |
| wait4 | 260 | pid_t wait4(pid, status, options, rusage) | DONE |
| sched_yield | 124 | int sched_yield(void) | DONE |

### 7.1.2 内存管理

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| brk | 214 | int brk(void *addr) | DONE |
| mmap | 222 | void *mmap(...) | DONE |
| munmap | 215 | int munmap(void *addr, size_t len) | DONE |

### 7.1.3 文件系统

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| getcwd | 17 | char *getcwd(char *buf, size_t size) | DONE |
| dup | 23 | int dup(int oldfd) | DONE |
| dup3 | 24 | int dup3(int oldfd, int newfd, int flags) | DONE |
| mkdirat | 34 | int mkdirat(int dirfd, const char *path, mode_t mode) | DONE |
| unlinkat | 35 | int unlinkat(int dirfd, const char *path, int flags) | DONE |
| umount2 | 39 | int umount2(const char *target, int flags) | DONE |
| mount | 40 | int mount(...) | DONE |
| chdir | 49 | int chdir(const char *path) | DONE |
| openat | 56 | int openat(int dirfd, const char *path, int flags, mode_t mode) | DONE |
| close | 57 | int close(int fd) | DONE |
| pipe2 | 59 | int pipe2(int pipefd[2], int flags) | DONE |
| getdents64 | 61 | int getdents64(int fd, void *dirp, size_t count) | DONE |
| read | 63 | ssize_t read(int fd, void *buf, size_t count) | DONE |
| write | 64 | ssize_t write(int fd, const void *buf, size_t count) | DONE |
| fstat | 80 | int fstat(int fd, struct stat *statbuf) | DONE |

### 7.1.4 时间

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| nanosleep | 101 | int nanosleep(const struct timespec *req, struct timespec *rem) | DONE |
| clock_gettime | 113 | int clock_gettime(clockid_t clockid, struct timespec *tp) | DONE |
| times | 153 | clock_t times(struct tms *buf) | DONE |
| gettimeofday | 169 | int gettimeofday(struct timeval *tv, struct timezone *tz) | DONE |

### 7.1.5 信号

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| rt_sigaction | 134 | int rt_sigaction(...) | DONE |
| rt_sigprocmask | 135 | int rt_sigprocmask(...) | DONE |

### 7.1.6 其他

| 系统调用 | 编号 | 原型 | 状态 |
|----------|------|------|------|
| uname | 160 | int uname(struct utsname *buf) | DONE |
| prlimit64 | 261 | int prlimit64(...) | DONE |

---

## 7.2 测试通过情况 (88分)

| 测试 | 通过/总计 |
|------|-----------|
| test_brk | 3/3 |
| test_chdir | 2/3 |
| test_clone | 0/4 |
| test_close | 2/2 |
| test_dup | 2/2 |
| test_dup2 | 2/2 |
| test_execve | 3/3 |
| test_exit | 2/2 |
| test_fork | 3/3 |
| test_fstat | 3/3 |
| test_getcwd | 2/2 |
| test_getdents | 0/5 |
| test_getpid | 3/3 |
| test_getppid | 2/2 |
| test_gettimeofday | 3/3 |
| test_mkdir | 3/3 |
| test_mmap | 3/3 |
| test_mount | 5/5 |
| test_munmap | 4/4 |
| test_open | 3/3 |
| test_openat | 4/4 |
| test_pipe | 0/4 |
| test_read | 3/3 |
| test_sleep | 2/2 |
| test_times | 6/6 |
| test_umount | 5/5 |
| test_uname | 2/2 |
| test_unlink | 2/2 |
| test_wait | 4/4 |
| test_waitpid | 4/4 |
| test_write | 2/2 |
| test_yield | 4/4 |

---

## 7.3 待改进项

1. test_clone (0/4): 实现线程支持
2. test_pipe (0/4): 修复管道测试
3. test_getdents (0/5): 修复目录读取

---

文档生成时间: 2026-01-02

