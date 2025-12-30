# RspinoOS - 进程管理设计

## 概述

进程管理负责：
1. 进程控制块 (PCB) 管理
2. 进程调度
3. 进程生命周期 (创建、执行、等待、退出)

---

## 进程控制块 (PCB)

### 数据结构

```rust
pub struct Process {
    /// 进程 ID
    pid: Pid,
    /// 父进程 (弱引用避免循环)
    parent: Option<Weak<Process>>,
    /// 子进程列表
    children: Mutex<Vec<Arc<Process>>>,
    /// 进程状态
    state: AtomicU8,
    /// 退出码
    exit_code: AtomicI32,
    /// 地址空间
    memory_set: Mutex<MemorySet>,
    /// 文件描述符表
    fd_table: Mutex<FdTable>,
    /// 当前工作目录
    cwd: Mutex<String>,
    /// 用户上下文
    context: UnsafeCell<UserContext>,
    /// 内核栈
    kstack: KernelStack,
}

/// 进程状态
#[repr(u8)]
pub enum ProcessState {
    Ready = 0,      // 就绪
    Running = 1,    // 运行中
    Blocked = 2,    // 阻塞
    Zombie = 3,     // 僵尸 (已退出，等待 wait)
}
```

### 进程 ID 分配

```rust
static NEXT_PID: AtomicU32 = AtomicU32::new(1);

pub fn alloc_pid() -> Pid {
    Pid(NEXT_PID.fetch_add(1, Ordering::Relaxed))
}
```

---

## 内核栈

```rust
const KERNEL_STACK_SIZE: usize = 64 * 1024;  // 64 KB

pub struct KernelStack {
    data: Box<[u8; KERNEL_STACK_SIZE]>,
}

impl KernelStack {
    pub fn new() -> Self {
        Self {
            data: Box::new([0u8; KERNEL_STACK_SIZE]),
        }
    }
    
    /// 获取栈顶地址 (栈向下增长)
    pub fn top(&self) -> usize {
        self.data.as_ptr() as usize + KERNEL_STACK_SIZE
    }
}
```

---

## 用户上下文

```rust
#[repr(C)]
pub struct UserContext {
    /// 通用寄存器 x0-x31
    pub regs: [usize; 32],
    /// 浮点寄存器 (可选)
    // pub fregs: [usize; 32],
    /// sepc - 用户程序计数器
    pub sepc: usize,
    /// sstatus - 状态寄存器
    pub sstatus: usize,
}

impl UserContext {
    pub fn new(entry: usize, sp: usize) -> Self {
        let mut ctx = Self::default();
        ctx.sepc = entry;
        ctx.regs[2] = sp;  // sp = x2
        // 设置 sstatus: SPP=0 (返回用户态), SPIE=1 (启用中断)
        ctx.sstatus = 0x20;
        ctx
    }
    
    /// 系统调用参数
    pub fn a7(&self) -> usize { self.regs[17] }
    pub fn a0(&self) -> usize { self.regs[10] }
    pub fn a1(&self) -> usize { self.regs[11] }
    pub fn a2(&self) -> usize { self.regs[12] }
    pub fn a3(&self) -> usize { self.regs[13] }
    pub fn a4(&self) -> usize { self.regs[14] }
    pub fn a5(&self) -> usize { self.regs[15] }
    
    /// 设置返回值
    pub fn set_a0(&mut self, val: usize) {
        self.regs[10] = val;
    }
}
```

---

## 进程调度

### 调度器设计

使用**简单轮转调度 (Round-Robin)**：
- 每个进程分配固定时间片
- 时间片用完或主动让出后切换
- 实现简单，满足测试需求

```rust
pub struct Scheduler {
    /// 就绪队列
    ready_queue: VecDeque<Arc<Process>>,
    /// 当前运行的进程 (每 CPU)
    current: Option<Arc<Process>>,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            ready_queue: VecDeque::new(),
            current: None,
        }
    }
    
    /// 添加进程到就绪队列
    pub fn add(&mut self, proc: Arc<Process>) {
        proc.set_state(ProcessState::Ready);
        self.ready_queue.push_back(proc);
    }
    
    /// 选择下一个进程
    pub fn pick_next(&mut self) -> Option<Arc<Process>> {
        self.ready_queue.pop_front()
    }
    
    /// 让出 CPU
    pub fn yield_current(&mut self) {
        if let Some(current) = self.current.take() {
            if current.state() == ProcessState::Running {
                current.set_state(ProcessState::Ready);
                self.ready_queue.push_back(current);
            }
        }
    }
}

static SCHEDULER: Mutex<Scheduler> = Mutex::new(Scheduler::new());
```

### 上下文切换

```rust
#[naked]
unsafe extern "C" fn context_switch(
    old_ctx: *mut UserContext,
    new_ctx: *const UserContext,
) {
    asm!(
        // 保存 callee-saved 寄存器到 old_ctx
        "sd ra, 0*8(a0)",
        "sd sp, 1*8(a0)",
        "sd s0, 2*8(a0)",
        // ... 保存 s1-s11
        
        // 从 new_ctx 恢复寄存器
        "ld ra, 0*8(a1)",
        "ld sp, 1*8(a1)",
        "ld s0, 2*8(a1)",
        // ... 恢复 s1-s11
        
        "ret",
        options(noreturn)
    )
}
```

---

## 进程创建 (clone/fork)

### clone 实现

```rust
impl Process {
    pub fn fork(parent: &Arc<Process>, parent_ctx: &UserContext) -> Result<Arc<Process>, ForkError> {
        // 1. 分配新 PID
        let pid = alloc_pid();
        
        // 2. 复制地址空间
        let memory_set = parent.memory_set.lock().fork();
        
        // 3. 复制文件描述符表
        let fd_table = parent.fd_table.lock().clone();
        
        // 4. 复制工作目录
        let cwd = parent.cwd.lock().clone();
        
        // 5. 复制用户上下文
        let mut context = parent_ctx.clone();
        context.set_a0(0);  // 子进程返回 0
        
        // 6. 创建新进程
        let child = Arc::new(Process {
            pid,
            parent: Some(Arc::downgrade(parent)),
            children: Mutex::new(Vec::new()),
            state: AtomicU8::new(ProcessState::Ready as u8),
            exit_code: AtomicI32::new(0),
            memory_set: Mutex::new(memory_set),
            fd_table: Mutex::new(fd_table),
            cwd: Mutex::new(cwd),
            context: UnsafeCell::new(context),
            kstack: KernelStack::new(),
        });
        
        // 7. 添加到父进程的子进程列表
        parent.children.lock().push(child.clone());
        
        Ok(child)
    }
}
```

---

## 程序执行 (execve)

### ELF 加载

```rust
pub fn load_elf(elf_data: &[u8]) -> Result<(MemorySet, VirtAddr, VirtAddr), ElfError> {
    let elf = ElfFile::parse(elf_data)?;
    let mut memory_set = MemorySet::new_user();
    
    // 映射各个 LOAD 段
    for ph in elf.program_headers() {
        if ph.p_type != PT_LOAD {
            continue;
        }
        
        let start_va = VirtAddr(ph.p_vaddr as usize);
        let end_va = VirtAddr((ph.p_vaddr + ph.p_memsz) as usize);
        let data = &elf_data[ph.p_offset as usize..(ph.p_offset + ph.p_filesz) as usize];
        
        let perm = MapPermission::from_elf_flags(ph.p_flags);
        memory_set.push_with_data(start_va, end_va, perm, data)?;
    }
    
    // 设置 brk 起始位置
    let brk_start = page_ceil(memory_set.highest_address());
    
    // 分配用户栈
    let stack_top = VirtAddr(USER_STACK_TOP);
    let stack_bottom = stack_top - USER_STACK_SIZE;
    memory_set.map_area(stack_bottom, stack_top, MapPermission::R | MapPermission::W | MapPermission::U)?;
    
    Ok((memory_set, VirtAddr(elf.entry_point() as usize), brk_start))
}
```

### execve 实现

```rust
pub fn do_execve(
    proc: &Process,
    elf_data: &[u8],
    args: &[String],
    envs: &[String],
) -> Result<(usize, usize), ExecError> {
    // 1. 加载 ELF
    let (memory_set, entry, brk_start) = load_elf(elf_data)?;
    
    // 2. 替换地址空间
    *proc.memory_set.lock() = memory_set;
    
    // 3. 设置用户栈
    let sp = setup_user_stack(proc, args, envs)?;
    
    // 4. 处理 CLOEXEC 文件描述符
    proc.fd_table.lock().handle_cloexec();
    
    Ok((entry.0, sp))
}

/// 设置用户栈 (参数、环境变量、auxv)
fn setup_user_stack(
    proc: &Process,
    args: &[String],
    envs: &[String],
) -> Result<usize, ExecError> {
    let mut sp = USER_STACK_TOP;
    
    // 在栈上分配字符串空间
    let mut arg_ptrs = Vec::new();
    for arg in args {
        sp -= arg.len() + 1;
        copy_to_user(sp, arg.as_bytes())?;
        copy_to_user(sp + arg.len(), &[0u8])?;
        arg_ptrs.push(sp);
    }
    
    let mut env_ptrs = Vec::new();
    for env in envs {
        sp -= env.len() + 1;
        copy_to_user(sp, env.as_bytes())?;
        copy_to_user(sp + env.len(), &[0u8])?;
        env_ptrs.push(sp);
    }
    
    // 对齐
    sp = sp & !0xF;
    
    // auxv (简化版)
    sp -= 16;
    copy_to_user(sp, &[0usize; 2])?;  // AT_NULL
    
    // envp
    sp -= 8;
    copy_to_user(sp, &[0usize])?;  // NULL 终止
    for ptr in env_ptrs.iter().rev() {
        sp -= 8;
        copy_to_user(sp, &ptr.to_ne_bytes())?;
    }
    
    // argv
    sp -= 8;
    copy_to_user(sp, &[0usize])?;  // NULL 终止
    for ptr in arg_ptrs.iter().rev() {
        sp -= 8;
        copy_to_user(sp, &ptr.to_ne_bytes())?;
    }
    
    // argc
    sp -= 8;
    copy_to_user(sp, &args.len().to_ne_bytes())?;
    
    Ok(sp)
}
```

---

## 进程等待 (wait4)

```rust
impl Process {
    /// 查找已退出的子进程
    pub fn find_zombie_child(&self, pid: i32) -> Option<Arc<Process>> {
        let children = self.children.lock();
        
        for child in children.iter() {
            if pid == -1 || pid == child.pid.0 as i32 {
                if child.state() == ProcessState::Zombie {
                    return Some(child.clone());
                }
            }
        }
        None
    }
    
    /// 移除子进程
    pub fn remove_child(&self, pid: Pid) {
        self.children.lock().retain(|c| c.pid != pid);
    }
    
    /// 等待子进程 (阻塞)
    pub fn wait_child(&self) {
        // 将当前进程设为阻塞状态
        self.set_state(ProcessState::Blocked);
        // 触发调度
        schedule();
    }
}
```

---

## 进程退出 (exit)

```rust
impl Process {
    pub fn exit(&self, exit_code: i32) {
        // 1. 设置退出码
        self.exit_code.store(exit_code, Ordering::SeqCst);
        
        // 2. 设置为僵尸状态
        self.set_state(ProcessState::Zombie);
        
        // 3. 关闭所有文件描述符
        self.fd_table.lock().close_all();
        
        // 4. 将子进程移交给 init 进程
        let mut children = self.children.lock();
        let init = get_init_process();
        for child in children.drain(..) {
            child.set_parent(Arc::downgrade(&init));
            init.children.lock().push(child);
        }
        
        // 5. 唤醒父进程 (如果在等待)
        if let Some(parent) = self.parent.as_ref().and_then(|p| p.upgrade()) {
            if parent.state() == ProcessState::Blocked {
                parent.set_state(ProcessState::Ready);
                SCHEDULER.lock().add(parent);
            }
        }
        
        // 6. 释放地址空间
        *self.memory_set.lock() = MemorySet::empty();
        
        // 7. 触发调度
        schedule();
    }
}
```

---

## 初始进程 (init)

```rust
pub fn create_init_process() -> Arc<Process> {
    // 加载 init 程序
    let elf_data = fs::read("/init").expect("Failed to read /init");
    let (memory_set, entry, brk_start) = load_elf(&elf_data).expect("Failed to load init");
    
    let init = Arc::new(Process {
        pid: Pid(1),
        parent: None,
        children: Mutex::new(Vec::new()),
        state: AtomicU8::new(ProcessState::Ready as u8),
        exit_code: AtomicI32::new(0),
        memory_set: Mutex::new(memory_set),
        fd_table: Mutex::new(FdTable::new_with_stdio()),
        cwd: Mutex::new(String::from("/")),
        context: UnsafeCell::new(UserContext::new(entry.0, USER_STACK_TOP)),
        kstack: KernelStack::new(),
    });
    
    // 设置为全局 init
    INIT_PROCESS.call_once(|| init.clone());
    
    init
}
```

---

## 简化设计说明

相比 StarryOS/starry-mix，我们做了以下简化：

1. **无 Session/ProcessGroup**
   - oscomp 测试不需要完整的作业控制
   - 仅维护简单的父子关系

2. **无信号机制**
   - 初期不实现信号
   - exit 时直接清理，不发送 SIGCHLD

3. **单线程进程**
   - 每个进程只有一个线程
   - clone 时不支持 CLONE_VM 等线程相关标志

4. **同步调度**
   - 不使用异步机制
   - 阻塞操作直接切换进程

---

## 测试计划

### 单元测试
- 进程创建与销毁
- 父子关系维护
- 调度器轮转

### 集成测试
- fork + exit + wait 组合
- execve 加载测试程序
- 多进程并发执行
