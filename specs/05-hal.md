# RspinoOS - 硬件抽象层设计

## 概述

硬件抽象层 (HAL) 提供与硬件交互的统一接口，隔离架构相关代码。

主要功能：
1. 内核启动与初始化
2. 中断与异常处理
3. 页表操作
4. 时钟与定时器
5. 控制台输入输出
6. 块设备操作

---

## 复用策略

基于 ArceOS 的 HAL 进行适配：
- **复用**: axhal, axconfig, axlog
- **适配**: 中断处理、用户态切换
- **新增**: 用户内存访问接口

---

## 内核启动流程

```
OpenSBI
    │
    │ jump to _start
    ▼
┌───────────────────────┐
│   _start (entry.S)    │
│   - 设置栈指针         │
│   - 清零 BSS          │
│   - 跳转 rust_main    │
└───────────┬───────────┘
            │
            ▼
┌───────────────────────┐
│   rust_main           │
│   - 初始化 HAL        │
│   - 初始化内存分配器   │
│   - 初始化中断        │
│   - 初始化文件系统     │
│   - 创建 init 进程    │
│   - 启动调度器        │
└───────────────────────┘
```

### 启动代码

```asm
# entry.S
.section .text.entry
.globl _start
_start:
    # 设置内核栈
    la sp, boot_stack_top
    
    # 清零 BSS
    la t0, sbss
    la t1, ebss
clear_bss:
    bgeu t0, t1, clear_bss_done
    sd zero, (t0)
    addi t0, t0, 8
    j clear_bss
clear_bss_done:
    
    # 跳转到 Rust 入口
    call rust_main
    
    # 不应返回
    j .

.section .bss.stack
.globl boot_stack
boot_stack:
    .space 4096 * 16  # 64 KB
.globl boot_stack_top
boot_stack_top:
```

### Rust 主函数

```rust
#[no_mangle]
pub extern "C" fn rust_main() -> ! {
    // 初始化日志
    logging::init();
    info!("RspinoOS starting...");
    
    // 初始化 HAL
    hal::init();
    
    // 初始化内存分配器
    mm::init();
    
    // 初始化中断
    trap::init();
    
    // 初始化文件系统
    fs::init();
    
    // 创建 init 进程
    let init = task::create_init_process();
    scheduler::add(init);
    
    // 启动调度循环
    scheduler::run();
    
    unreachable!()
}
```

---

## 中断与异常处理

### Trap 入口

```rust
#[naked]
#[no_mangle]
pub unsafe extern "C" fn trap_entry() {
    asm!(
        // 交换 sscratch 和 sp
        "csrrw sp, sscratch, sp",
        // 如果来自内核态 (sscratch == 0)
        "bnez sp, 1f",
        "csrr sp, sscratch",
        "1:",
        
        // 保存通用寄存器
        "addi sp, sp, -34*8",
        "sd x1, 1*8(sp)",
        // ... 保存 x3-x31
        
        // 保存 sepc, sstatus
        "csrr t0, sepc",
        "csrr t1, sstatus",
        "sd t0, 32*8(sp)",
        "sd t1, 33*8(sp)",
        
        // 调用 Rust 处理函数
        "mv a0, sp",
        "call trap_handler",
        
        // 恢复 sepc, sstatus
        "ld t0, 32*8(sp)",
        "ld t1, 33*8(sp)",
        "csrw sepc, t0",
        "csrw sstatus, t1",
        
        // 恢复通用寄存器
        "ld x1, 1*8(sp)",
        // ... 恢复 x3-x31
        "addi sp, sp, 34*8",
        
        // 返回
        "csrrw sp, sscratch, sp",
        "sret",
        options(noreturn)
    )
}
```

### Trap 处理

```rust
#[no_mangle]
pub extern "C" fn trap_handler(ctx: &mut TrapContext) {
    let scause = scause::read();
    let stval = stval::read();
    
    match scause.cause() {
        // 时钟中断
        Trap::Interrupt(Interrupt::SupervisorTimer) => {
            timer::tick();
            scheduler::schedule();
        }
        
        // 外部中断
        Trap::Interrupt(Interrupt::SupervisorExternal) => {
            external_interrupt_handler();
        }
        
        // 系统调用
        Trap::Exception(Exception::UserEnvCall) => {
            ctx.sepc += 4;  // 跳过 ecall 指令
            syscall::handle(ctx);
        }
        
        // 缺页异常
        Trap::Exception(Exception::LoadPageFault) |
        Trap::Exception(Exception::StorePageFault) => {
            let is_write = matches!(scause.cause(), Trap::Exception(Exception::StorePageFault));
            if !mm::handle_page_fault(VirtAddr(stval), is_write) {
                // 无法处理，终止进程
                task::current_exit(-1);
            }
        }
        
        // 非法指令
        Trap::Exception(Exception::IllegalInstruction) => {
            warn!("Illegal instruction at {:#x}", ctx.sepc);
            task::current_exit(-1);
        }
        
        _ => {
            panic!("Unhandled trap: {:?}, stval={:#x}", scause.cause(), stval);
        }
    }
}
```

---

## 用户态切换

### 进入用户态

```rust
pub fn run_user(ctx: &mut UserContext) -> TrapReason {
    // 设置页表
    let satp = current_process().memory_set().satp();
    unsafe { satp::write(satp) }
    sfence_vma_all();
    
    // 设置中断返回地址和状态
    sepc::write(ctx.sepc);
    sstatus::write(ctx.sstatus);
    
    // 恢复用户寄存器并返回
    unsafe {
        restore_user_context(ctx);
    }
    
    // 从 trap 返回后解析原因
    parse_trap_reason()
}

pub enum TrapReason {
    Syscall,
    Interrupt,
    PageFault { addr: usize, is_write: bool },
    Exception { cause: usize },
}
```

---

## 时钟与定时器

```rust
/// 时钟频率 (Hz)
const CLOCK_FREQ: usize = 10_000_000;  // 10 MHz for QEMU

/// 时间片 (毫秒)
const TIME_SLICE_MS: usize = 10;

/// 初始化定时器
pub fn init() {
    // 设置第一次中断
    set_next_trigger();
    // 启用时钟中断
    sie::set_stimer();
}

/// 设置下一次时钟中断
pub fn set_next_trigger() {
    let time = time::read() + CLOCK_FREQ / 1000 * TIME_SLICE_MS;
    sbi::set_timer(time as u64);
}

/// 时钟中断处理
pub fn tick() {
    set_next_trigger();
}

/// 获取当前时间 (秒 + 纳秒)
pub fn now() -> (u64, u64) {
    let ticks = time::read();
    let secs = ticks / CLOCK_FREQ;
    let nanos = (ticks % CLOCK_FREQ) * 1_000_000_000 / CLOCK_FREQ;
    (secs, nanos)
}

/// 睡眠
pub fn sleep(duration: Duration) {
    let target = time::read() + duration.as_micros() as usize * CLOCK_FREQ / 1_000_000;
    while time::read() < target {
        scheduler::yield_now();
    }
}
```

---

## 控制台 I/O

```rust
/// 写入控制台
pub fn console_write(bytes: &[u8]) {
    for &byte in bytes {
        sbi::console_putchar(byte as usize);
    }
}

/// 读取控制台
pub fn console_read(buf: &mut [u8]) -> usize {
    for i in 0..buf.len() {
        match sbi::console_getchar() as i32 {
            -1 => return i,
            c => buf[i] = c as u8,
        }
    }
    buf.len()
}

/// 打印宏
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::hal::console_write(format_args!($($arg)*).to_string().as_bytes())
    };
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}
```

---

## 块设备

```rust
/// VirtIO 块设备 (基于 ArceOS 驱动)
pub struct VirtIOBlock {
    inner: VirtIOBlk<HalImpl>,
}

impl VirtIOBlock {
    pub fn new(header: usize) -> Self {
        let blk = VirtIOBlk::new(unsafe { &mut *(header as *mut VirtIOHeader) })
            .expect("Failed to init VirtIO block device");
        Self { inner: blk }
    }
}

impl BlockDevice for VirtIOBlock {
    fn read_block(&self, block_id: usize, buf: &mut [u8]) -> Result<(), IoError> {
        self.inner.read_block(block_id as u64, buf)
            .map_err(|_| IoError::DeviceError)
    }
    
    fn write_block(&self, block_id: usize, buf: &[u8]) -> Result<(), IoError> {
        self.inner.write_block(block_id as u64, buf)
            .map_err(|_| IoError::DeviceError)
    }
    
    fn block_size(&self) -> usize {
        512
    }
}
```

---

## SBI 调用封装

```rust
mod sbi {
    const SBI_SET_TIMER: usize = 0;
    const SBI_CONSOLE_PUTCHAR: usize = 1;
    const SBI_CONSOLE_GETCHAR: usize = 2;
    const SBI_SHUTDOWN: usize = 8;
    
    fn sbi_call(which: usize, arg0: usize) -> usize {
        let ret;
        unsafe {
            asm!(
                "ecall",
                inout("a0") arg0 => ret,
                in("a7") which,
            );
        }
        ret
    }
    
    pub fn set_timer(stime: u64) {
        sbi_call(SBI_SET_TIMER, stime as usize);
    }
    
    pub fn console_putchar(c: usize) {
        sbi_call(SBI_CONSOLE_PUTCHAR, c);
    }
    
    pub fn console_getchar() -> usize {
        sbi_call(SBI_CONSOLE_GETCHAR, 0)
    }
    
    pub fn shutdown() -> ! {
        sbi_call(SBI_SHUTDOWN, 0);
        unreachable!()
    }
}
```

---

## 链接脚本

```ld
/* linker.ld */
OUTPUT_ARCH(riscv)
ENTRY(_start)

BASE_ADDR = 0x80200000;

SECTIONS {
    . = BASE_ADDR;
    
    skernel = .;
    
    .text : {
        stext = .;
        *(.text.entry)
        *(.text .text.*)
        etext = .;
    }
    
    .rodata : ALIGN(4K) {
        srodata = .;
        *(.rodata .rodata.*)
        erodata = .;
    }
    
    .data : ALIGN(4K) {
        sdata = .;
        *(.data .data.*)
        edata = .;
    }
    
    .bss : ALIGN(4K) {
        sbss = .;
        *(.bss .bss.*)
        *(.sbss .sbss.*)
        ebss = .;
    }
    
    ekernel = .;
}
```

---

## 测试计划

### 单元测试
- SBI 调用验证
- 时钟读取
- 控制台输出

### 集成测试
- 内核启动流程
- 中断处理
- 用户态切换
