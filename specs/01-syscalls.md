# RspinoOS - 系统调用设计

## 概述

系统调用遵循 RISC-V ABI：
- 调用号: `a7` 寄存器
- 参数: `a0-a5` 寄存器 (最多 6 个)
- 返回值: `a0` 寄存器
- 错误时返回负的错误码 (如 `-EINVAL`)

---

## 系统调用入口

### 陷入处理流程

```
User Space
    │
    │ ecall
    ▼
┌───────────────────────┐
│   trap_handler        │
│   (保存上下文)         │
└───────────┬───────────┘
            │
            ▼
┌───────────────────────┐
│   syscall_dispatch    │
│   (根据 a7 分发)       │
└───────────┬───────────┘
            │
            ▼
┌───────────────────────┐
│   sys_xxx 具体实现     │
│   (参数校验、执行)     │
└───────────┬───────────┘
            │
            ▼
┌───────────────────────┐
│   返回用户态           │
│   (恢复上下文)         │
└───────────────────────┘
```

### 调度器实现

```rust
pub fn syscall_dispatch(uctx: &mut UserContext) {
    let sysno = uctx.a7();
    let args = [uctx.a0(), uctx.a1(), uctx.a2(), 
                uctx.a3(), uctx.a4(), uctx.a5()];
    
    let result = match sysno {
        // 文件系统
        SYS_GETCWD => sys_getcwd(args[0], args[1]),
        SYS_OPENAT => sys_openat(args[0] as _, args[1], args[2] as _, args[3] as _),
        SYS_CLOSE => sys_close(args[0] as _),
        SYS_READ => sys_read(args[0] as _, args[1], args[2]),
        SYS_WRITE => sys_write(args[0] as _, args[1], args[2]),
        // ... 其他 syscall
        _ => Err(SysError::ENOSYS),
    };
    
    uctx.set_a0(result.unwrap_or_else(|e| -e.code() as usize));
}
```

---

## 文件系统 Syscall

### SYS_getcwd (17)

```rust
/// 获取当前工作目录
/// buf: 缓冲区地址 (可为 NULL，由内核分配)
/// size: 缓冲区大小
/// 返回: 成功返回 buf 指针，失败返回 NULL
fn sys_getcwd(buf: usize, size: usize) -> SysResult<usize> {
    let cwd = current_process().cwd();
    
    if buf == 0 {
        // 内核分配模式 - 简化处理，直接返回错误
        return Err(SysError::EINVAL);
    }
    
    if cwd.len() + 1 > size {
        return Err(SysError::ERANGE);
    }
    
    // 拷贝到用户空间
    copy_to_user(buf, cwd.as_bytes())?;
    copy_to_user(buf + cwd.len(), &[0u8])?; // null 终止符
    
    Ok(buf)
}
```

### SYS_openat (56)

```rust
/// 打开或创建文件
/// dirfd: 目录 fd (AT_FDCWD = -100 表示当前目录)
/// pathname: 文件路径
/// flags: 打开标志 (O_RDONLY, O_WRONLY, O_RDWR, O_CREAT, ...)
/// mode: 创建时的权限
fn sys_openat(dirfd: i32, pathname: usize, flags: u32, mode: u32) -> SysResult<usize> {
    let path = read_cstring_from_user(pathname)?;
    let abs_path = resolve_path(dirfd, &path)?;
    
    let file = vfs::open(&abs_path, OpenFlags::from_bits(flags), mode)?;
    let fd = current_process().fd_table().insert(file)?;
    
    Ok(fd as usize)
}
```

### SYS_read (63) / SYS_write (64)

```rust
fn sys_read(fd: i32, buf: usize, count: usize) -> SysResult<usize> {
    let file = current_process().fd_table().get(fd)?;
    
    // 分配临时内核缓冲区
    let mut kbuf = vec![0u8; count.min(PAGE_SIZE)];
    let n = file.read(&mut kbuf)?;
    
    // 拷贝到用户空间
    copy_to_user(buf, &kbuf[..n])?;
    Ok(n)
}

fn sys_write(fd: i32, buf: usize, count: usize) -> SysResult<usize> {
    let file = current_process().fd_table().get(fd)?;
    
    // 从用户空间拷贝
    let kbuf = copy_from_user(buf, count)?;
    let n = file.write(&kbuf)?;
    
    Ok(n)
}
```

### SYS_pipe2 (59)

```rust
fn sys_pipe2(pipefd: usize, flags: u32) -> SysResult<usize> {
    let (read_end, write_end) = Pipe::new();
    
    let fd_table = current_process().fd_table();
    let read_fd = fd_table.insert(read_end)?;
    let write_fd = fd_table.insert(write_end)?;
    
    // 写入用户空间 [read_fd, write_fd]
    copy_to_user(pipefd, &(read_fd as i32).to_ne_bytes())?;
    copy_to_user(pipefd + 4, &(write_fd as i32).to_ne_bytes())?;
    
    Ok(0)
}
```

---

## 进程管理 Syscall

### SYS_clone (220)

```rust
/// 创建子进程
/// flags: 克隆标志 (SIGCHLD, CLONE_VM, ...)
/// stack: 新进程栈指针 (0 表示共享父进程栈)
/// ptid: 父线程 ID 存储地址
/// tls: TLS 描述符
/// ctid: 子线程 ID 存储地址
fn sys_clone(
    uctx: &UserContext,
    flags: usize,
    stack: usize,
    ptid: usize,
    tls: usize,
    ctid: usize,
) -> SysResult<usize> {
    let parent = current_process();
    let child = Process::fork(parent, uctx)?;
    
    if stack != 0 {
        child.set_user_sp(stack);
    }
    
    // 子进程返回 0
    child.context_mut().set_a0(0);
    
    // 加入调度队列
    scheduler::add_task(child.clone());
    
    // 父进程返回子进程 PID
    Ok(child.pid() as usize)
}
```

### SYS_execve (221)

```rust
fn sys_execve(pathname: usize, argv: usize, envp: usize) -> SysResult<usize> {
    let path = read_cstring_from_user(pathname)?;
    let args = read_cstring_array_from_user(argv)?;
    let envs = read_cstring_array_from_user(envp)?;
    
    // 加载 ELF
    let elf_data = vfs::read_file(&path)?;
    let (entry, auxv) = elf_loader::load(&elf_data, current_process().memory_set())?;
    
    // 设置用户栈
    let sp = setup_user_stack(&args, &envs, &auxv)?;
    
    // 设置入口点和栈指针
    current_context_mut().set_entry(entry);
    current_context_mut().set_sp(sp);
    
    // 清除文件描述符的 CLOEXEC 标志
    current_process().fd_table().exec_close();
    
    Ok(0)  // execve 成功不返回
}
```

### SYS_wait4 (260)

```rust
fn sys_wait4(pid: i32, status: usize, options: u32) -> SysResult<usize> {
    let parent = current_process();
    
    loop {
        // 查找符合条件的已退出子进程
        if let Some(child) = parent.find_zombie_child(pid) {
            if status != 0 {
                let exit_code = child.exit_code();
                copy_to_user(status, &exit_code.to_ne_bytes())?;
            }
            parent.remove_child(child.pid());
            return Ok(child.pid() as usize);
        }
        
        // 无子进程
        if parent.children().is_empty() {
            return Err(SysError::ECHILD);
        }
        
        // WNOHANG: 不阻塞
        if options & WNOHANG != 0 {
            return Ok(0);
        }
        
        // 阻塞等待
        parent.wait_child();
    }
}
```

---

## 内存管理 Syscall

### SYS_brk (214)

```rust
fn sys_brk(new_brk: usize) -> SysResult<usize> {
    let proc = current_process();
    let mut mm = proc.memory_set();
    
    if new_brk == 0 {
        // 查询当前 brk
        return Ok(mm.brk());
    }
    
    let old_brk = mm.brk();
    
    if new_brk > old_brk {
        // 扩展堆
        mm.expand_brk(new_brk)?;
    } else if new_brk < old_brk {
        // 收缩堆
        mm.shrink_brk(new_brk)?;
    }
    
    Ok(mm.brk())
}
```

### SYS_mmap (222)

```rust
fn sys_mmap(
    addr: usize,
    len: usize,
    prot: u32,
    flags: u32,
    fd: i32,
    offset: usize,
) -> SysResult<usize> {
    if len == 0 {
        return Err(SysError::EINVAL);
    }
    
    let proc = current_process();
    let mut mm = proc.memory_set();
    
    let map_prot = MapPermission::from_prot(prot);
    let map_flags = MapFlags::from_bits(flags);
    
    if map_flags.contains(MapFlags::ANONYMOUS) {
        // 匿名映射
        let vaddr = mm.mmap_anonymous(addr, len, map_prot)?;
        Ok(vaddr)
    } else {
        // 文件映射
        let file = proc.fd_table().get(fd)?;
        let vaddr = mm.mmap_file(addr, len, map_prot, file, offset)?;
        Ok(vaddr)
    }
}
```

### SYS_munmap (215)

```rust
fn sys_munmap(addr: usize, len: usize) -> SysResult<usize> {
    let proc = current_process();
    let mut mm = proc.memory_set();
    
    mm.munmap(addr, len)?;
    Ok(0)
}
```

---

## 其他 Syscall

### SYS_uname (160)

```rust
#[repr(C)]
struct Utsname {
    sysname: [u8; 65],
    nodename: [u8; 65],
    release: [u8; 65],
    version: [u8; 65],
    machine: [u8; 65],
    domainname: [u8; 65],
}

fn sys_uname(buf: usize) -> SysResult<usize> {
    let mut uts = Utsname::default();
    
    copy_str(&mut uts.sysname, "RspinoOS");
    copy_str(&mut uts.nodename, "rspinos");
    copy_str(&mut uts.release, "0.1.0");
    copy_str(&mut uts.version, "2024");
    copy_str(&mut uts.machine, "riscv64");
    
    copy_to_user(buf, &uts)?;
    Ok(0)
}
```

### SYS_nanosleep (101)

```rust
fn sys_nanosleep(req: usize, rem: usize) -> SysResult<usize> {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }
    
    let ts: Timespec = copy_from_user_struct(req)?;
    let duration = Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32);
    
    // 睡眠
    timer::sleep(duration);
    
    // 正常醒来，rem 置 0
    if rem != 0 {
        copy_to_user(rem, &Timespec { tv_sec: 0, tv_nsec: 0 })?;
    }
    
    Ok(0)
}
```

---

## 错误处理

### 错误码定义

```rust
#[repr(i32)]
pub enum SysError {
    EPERM = 1,      // 操作不允许
    ENOENT = 2,     // 文件不存在
    ESRCH = 3,      // 进程不存在
    EINTR = 4,      // 被信号中断
    EIO = 5,        // I/O 错误
    EBADF = 9,      // 无效文件描述符
    ECHILD = 10,    // 无子进程
    ENOMEM = 12,    // 内存不足
    EACCES = 13,    // 权限不足
    EFAULT = 14,    // 无效地址
    EEXIST = 17,    // 文件已存在
    ENOTDIR = 20,   // 非目录
    EISDIR = 21,    // 是目录
    EINVAL = 22,    // 无效参数
    EMFILE = 24,    // 打开文件过多
    ENOSPC = 28,    // 空间不足
    ENOSYS = 38,    // 未实现的系统调用
    ENOTEMPTY = 39, // 目录非空
    ERANGE = 34,    // 结果超出范围
}
```

### 用户内存访问

```rust
/// 安全地从用户空间拷贝数据
fn copy_from_user(src: usize, len: usize) -> SysResult<Vec<u8>> {
    // 1. 检查地址范围
    if !is_user_address(src) || !is_user_address(src + len) {
        return Err(SysError::EFAULT);
    }
    
    // 2. 检查页面是否有效
    let mm = current_process().memory_set();
    if !mm.check_readable(src, len) {
        return Err(SysError::EFAULT);
    }
    
    // 3. 执行拷贝
    let mut buf = vec![0u8; len];
    unsafe {
        core::ptr::copy_nonoverlapping(src as *const u8, buf.as_mut_ptr(), len);
    }
    Ok(buf)
}
```

---

## 测试计划

### 单元测试
每个 syscall 实现后编写对应的内核态测试。

### 集成测试
使用 oscomp 官方测试用例验证:
- `riscv-syscalls-testing/` 目录下的测试程序

### 验证命令
```bash
# 编译并运行测试
make test ARCH=riscv64

# 运行单个测试
make run TESTCASE=getpid
```
