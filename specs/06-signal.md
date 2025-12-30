# RspinoOS - 信号机制设计

## 概述

信号是 Unix/Linux 进程间通信和异常处理的核心机制。为提高兼容性，我们实现一个**基础信号框架**：
- 支持信号发送和挂起
- 支持信号处理器注册
- 支持信号屏蔽
- 实现关键信号的默认处理

---

## 信号列表

### 必须实现的信号

| 信号 | 编号 | 默认动作 | 说明 |
|------|------|----------|------|
| SIGHUP | 1 | Terminate | 挂起 |
| SIGINT | 2 | Terminate | 中断 (Ctrl+C) |
| SIGQUIT | 3 | Core | 退出 (Ctrl+\\) |
| SIGILL | 4 | Core | 非法指令 |
| SIGABRT | 6 | Core | 终止 |
| SIGFPE | 8 | Core | 浮点异常 |
| SIGKILL | 9 | Terminate | 强制终止 (不可捕获) |
| SIGSEGV | 11 | Core | 段错误 |
| SIGPIPE | 13 | Terminate | 管道断开 |
| SIGALRM | 14 | Terminate | 定时器 |
| SIGTERM | 15 | Terminate | 终止请求 |
| SIGCHLD | 17 | Ignore | 子进程状态变化 |
| SIGCONT | 18 | Continue | 继续执行 |
| SIGSTOP | 19 | Stop | 停止 (不可捕获) |
| SIGTSTP | 20 | Stop | 终端停止 |

### 信号默认动作

```rust
#[derive(Clone, Copy)]
pub enum SignalAction {
    Terminate,  // 终止进程
    Ignore,     // 忽略
    Core,       // 终止并产生 core dump
    Stop,       // 停止进程
    Continue,   // 继续执行
}

pub fn default_action(sig: Signal) -> SignalAction {
    match sig {
        SIGCHLD | SIGURG | SIGWINCH => SignalAction::Ignore,
        SIGSTOP | SIGTSTP | SIGTTIN | SIGTTOU => SignalAction::Stop,
        SIGCONT => SignalAction::Continue,
        SIGQUIT | SIGILL | SIGTRAP | SIGABRT | SIGFPE | SIGSEGV | SIGBUS | SIGSYS => {
            SignalAction::Core
        }
        _ => SignalAction::Terminate,
    }
}
```

---

## 数据结构

### 信号集

```rust
/// 信号集 (位图，64 位支持 64 个信号)
#[derive(Clone, Copy, Default)]
#[repr(transparent)]
pub struct SigSet(u64);

impl SigSet {
    pub const fn empty() -> Self { Self(0) }
    pub const fn full() -> Self { Self(!0) }
    
    pub fn add(&mut self, sig: Signal) {
        self.0 |= 1 << (sig.0 - 1);
    }
    
    pub fn remove(&mut self, sig: Signal) {
        self.0 &= !(1 << (sig.0 - 1));
    }
    
    pub fn contains(&self, sig: Signal) -> bool {
        (self.0 & (1 << (sig.0 - 1))) != 0
    }
    
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
    
    /// 返回第一个设置的信号
    pub fn first(&self) -> Option<Signal> {
        if self.0 == 0 {
            None
        } else {
            Some(Signal(self.0.trailing_zeros() as u8 + 1))
        }
    }
}
```

### 信号处理器

```rust
/// 信号处理器 (对应 sigaction)
#[derive(Clone)]
pub struct SignalHandler {
    /// 处理器类型
    pub handler: SignalHandlerType,
    /// 执行时屏蔽的信号
    pub mask: SigSet,
    /// 标志
    pub flags: SigActionFlags,
}

#[derive(Clone, Copy)]
pub enum SignalHandlerType {
    Default,   // SIG_DFL
    Ignore,    // SIG_IGN
    Handler(usize),  // 用户处理函数地址
}

bitflags! {
    pub struct SigActionFlags: u32 {
        const SA_NOCLDSTOP = 1;
        const SA_NOCLDWAIT = 2;
        const SA_SIGINFO = 4;
        const SA_RESTORER = 0x04000000;
        const SA_ONSTACK = 0x08000000;
        const SA_RESTART = 0x10000000;
        const SA_NODEFER = 0x40000000;
        const SA_RESETHAND = 0x80000000;
    }
}

impl Default for SignalHandler {
    fn default() -> Self {
        Self {
            handler: SignalHandlerType::Default,
            mask: SigSet::empty(),
            flags: SigActionFlags::empty(),
        }
    }
}
```

### 进程信号状态

```rust
/// 每个进程的信号状态
pub struct SignalState {
    /// 挂起的信号
    pending: SigSet,
    /// 屏蔽的信号
    blocked: SigSet,
    /// 信号处理器表 (1-64)
    handlers: [SignalHandler; 64],
}

impl SignalState {
    pub fn new() -> Self {
        Self {
            pending: SigSet::empty(),
            blocked: SigSet::empty(),
            handlers: array::from_fn(|_| SignalHandler::default()),
        }
    }
    
    /// 发送信号
    pub fn send(&mut self, sig: Signal) {
        if sig.0 > 0 && sig.0 <= 64 {
            self.pending.add(sig);
        }
    }
    
    /// 获取待处理的未屏蔽信号
    pub fn dequeue(&mut self) -> Option<Signal> {
        let deliverable = SigSet(self.pending.0 & !self.blocked.0);
        if let Some(sig) = deliverable.first() {
            self.pending.remove(sig);
            Some(sig)
        } else {
            None
        }
    }
    
    /// 检查是否有待处理信号
    pub fn has_pending(&self) -> bool {
        (self.pending.0 & !self.blocked.0) != 0
    }
}
```

---

## 信号发送

```rust
/// 向进程发送信号
pub fn send_signal(proc: &Process, sig: Signal) {
    // SIGKILL 和 SIGSTOP 不可屏蔽
    let mut signal_state = proc.signal_state.lock();
    signal_state.send(sig);
    
    // 如果进程阻塞，可能需要唤醒
    if proc.state() == ProcessState::Blocked {
        // 只有非屏蔽信号才唤醒
        if signal_state.has_pending() {
            proc.set_state(ProcessState::Ready);
            SCHEDULER.lock().add(proc.clone());
        }
    }
}

/// 向进程组发送信号
pub fn send_signal_to_group(pgid: Pid, sig: Signal) {
    for proc in all_processes() {
        if proc.pgid() == pgid {
            send_signal(&proc, sig);
        }
    }
}
```

---

## 信号处理

### 处理时机

在以下时机检查并处理信号：
1. 从内核返回用户态之前
2. 系统调用返回之前
3. 中断处理完成后

```rust
/// 检查并处理信号 (在返回用户态前调用)
pub fn handle_pending_signals(ctx: &mut UserContext) -> bool {
    let proc = current_process();
    let mut signal_state = proc.signal_state.lock();
    
    while let Some(sig) = signal_state.dequeue() {
        let handler = signal_state.handlers[sig.0 as usize - 1].clone();
        
        match handler.handler {
            SignalHandlerType::Ignore => {
                // 忽略信号
                continue;
            }
            SignalHandlerType::Default => {
                drop(signal_state);
                return execute_default_action(sig);
            }
            SignalHandlerType::Handler(addr) => {
                drop(signal_state);
                setup_signal_handler(ctx, sig, addr, &handler);
                return true;
            }
        }
    }
    
    false
}

/// 执行默认信号动作
fn execute_default_action(sig: Signal) -> bool {
    match default_action(sig) {
        SignalAction::Terminate | SignalAction::Core => {
            // 终止进程
            current_process().exit(128 + sig.0 as i32);
            false
        }
        SignalAction::Ignore => true,
        SignalAction::Stop => {
            // 停止进程 (简化处理)
            current_process().set_state(ProcessState::Blocked);
            true
        }
        SignalAction::Continue => {
            // 继续 (如果已停止)
            true
        }
    }
}
```

### 用户信号处理器

```rust
/// 设置用户信号处理器调用
fn setup_signal_handler(
    ctx: &mut UserContext,
    sig: Signal,
    handler_addr: usize,
    handler: &SignalHandler,
) {
    // 1. 在用户栈上构建 signal frame
    let mut sp = ctx.sp();
    
    // 预留 siginfo 和 ucontext (简化)
    sp -= core::mem::size_of::<SignalFrame>();
    let frame_addr = sp;
    
    let frame = SignalFrame {
        // 保存原始上下文用于 sigreturn
        saved_context: ctx.clone(),
        sig_num: sig.0 as u64,
        // restorer 地址 (用户提供或内核提供)
        restorer: handler.flags.contains(SigActionFlags::SA_RESTORER)
            .then_some(0)  // TODO: 从 handler 获取
            .unwrap_or(SIGNAL_TRAMPOLINE),
    };
    
    // 写入用户栈
    copy_to_user(frame_addr, &frame).expect("signal frame");
    
    // 2. 设置信号处理器的调用环境
    ctx.set_sp(sp);
    ctx.set_pc(handler_addr);
    ctx.set_a0(sig.0 as usize);  // 第一个参数: 信号编号
    ctx.set_ra(frame.restorer);   // 返回地址: sigreturn trampoline
}

#[repr(C)]
struct SignalFrame {
    saved_context: UserContext,
    sig_num: u64,
    restorer: usize,
}
```

### sigreturn

```rust
/// 信号处理器返回 (系统调用)
pub fn sys_rt_sigreturn(ctx: &mut UserContext) -> SysResult<usize> {
    let sp = ctx.sp();
    
    // 从用户栈恢复原始上下文
    let frame: SignalFrame = copy_from_user_struct(sp)?;
    
    // 恢复上下文
    *ctx = frame.saved_context;
    
    // 返回值从恢复的上下文中来
    Ok(ctx.a0())
}
```

---

## 信号相关 Syscall

### sys_rt_sigaction

```rust
#[repr(C)]
pub struct SigAction {
    pub sa_handler: usize,
    pub sa_flags: u64,
    pub sa_restorer: usize,
    pub sa_mask: SigSet,
}

pub fn sys_rt_sigaction(
    sig: i32,
    act: usize,
    oldact: usize,
    sigsetsize: usize,
) -> SysResult<usize> {
    if sigsetsize != 8 {
        return Err(SysError::EINVAL);
    }
    
    let sig = Signal(sig as u8);
    
    // SIGKILL 和 SIGSTOP 不可修改
    if sig == SIGKILL || sig == SIGSTOP {
        return Err(SysError::EINVAL);
    }
    
    let proc = current_process();
    let mut signal_state = proc.signal_state.lock();
    
    // 返回旧的处理器
    if oldact != 0 {
        let old_handler = &signal_state.handlers[sig.0 as usize - 1];
        let old_sa = SigAction {
            sa_handler: match old_handler.handler {
                SignalHandlerType::Default => 0,  // SIG_DFL
                SignalHandlerType::Ignore => 1,   // SIG_IGN
                SignalHandlerType::Handler(addr) => addr,
            },
            sa_flags: old_handler.flags.bits() as u64,
            sa_restorer: 0,
            sa_mask: old_handler.mask,
        };
        copy_to_user(oldact, &old_sa)?;
    }
    
    // 设置新的处理器
    if act != 0 {
        let new_sa: SigAction = copy_from_user_struct(act)?;
        signal_state.handlers[sig.0 as usize - 1] = SignalHandler {
            handler: match new_sa.sa_handler {
                0 => SignalHandlerType::Default,
                1 => SignalHandlerType::Ignore,
                addr => SignalHandlerType::Handler(addr),
            },
            mask: new_sa.sa_mask,
            flags: SigActionFlags::from_bits_truncate(new_sa.sa_flags as u32),
        };
    }
    
    Ok(0)
}
```

### sys_rt_sigprocmask

```rust
pub fn sys_rt_sigprocmask(
    how: i32,
    set: usize,
    oldset: usize,
    sigsetsize: usize,
) -> SysResult<usize> {
    if sigsetsize != 8 {
        return Err(SysError::EINVAL);
    }
    
    const SIG_BLOCK: i32 = 0;
    const SIG_UNBLOCK: i32 = 1;
    const SIG_SETMASK: i32 = 2;
    
    let proc = current_process();
    let mut signal_state = proc.signal_state.lock();
    
    // 返回旧的屏蔽集
    if oldset != 0 {
        copy_to_user(oldset, &signal_state.blocked)?;
    }
    
    // 修改屏蔽集
    if set != 0 {
        let new_set: SigSet = copy_from_user_struct(set)?;
        
        match how {
            SIG_BLOCK => signal_state.blocked.0 |= new_set.0,
            SIG_UNBLOCK => signal_state.blocked.0 &= !new_set.0,
            SIG_SETMASK => signal_state.blocked = new_set,
            _ => return Err(SysError::EINVAL),
        }
        
        // SIGKILL 和 SIGSTOP 不可屏蔽
        signal_state.blocked.remove(SIGKILL);
        signal_state.blocked.remove(SIGSTOP);
    }
    
    Ok(0)
}
```

### sys_kill

```rust
pub fn sys_kill(pid: i32, sig: i32) -> SysResult<usize> {
    let sig = Signal(sig as u8);
    
    if sig.0 == 0 {
        // sig=0 仅检查进程存在性
        return if find_process(Pid(pid as u32)).is_some() {
            Ok(0)
        } else {
            Err(SysError::ESRCH)
        };
    }
    
    match pid {
        pid if pid > 0 => {
            // 发送给指定进程
            let proc = find_process(Pid(pid as u32)).ok_or(SysError::ESRCH)?;
            send_signal(&proc, sig);
        }
        0 => {
            // 发送给当前进程组
            let pgid = current_process().pgid();
            send_signal_to_group(pgid, sig);
        }
        -1 => {
            // 发送给所有进程 (简化: 只发给有权限的)
            for proc in all_processes() {
                send_signal(&proc, sig);
            }
        }
        pid => {
            // 发送给指定进程组
            send_signal_to_group(Pid((-pid) as u32), sig);
        }
    }
    
    Ok(0)
}
```

---

## 与 oscomp 测试的兼容性

信号框架使以下场景更加兼容：

1. **SIGCHLD**: 子进程退出时通知父进程
2. **SIGPIPE**: 管道写入时对端关闭
3. **SIGSEGV**: 访问非法内存
4. **程序自定义信号处理**: 允许程序注册 handler

---

## 测试计划

### 单元测试
- 信号集操作
- 信号发送与排队
- 屏蔽集操作

### 集成测试
- kill 发送信号
- sigaction 注册处理器
- signal handler 执行与返回
