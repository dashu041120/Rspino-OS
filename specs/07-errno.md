# RspinoOS - 错误码定义

## 概述

完整的 Linux 错误码映射，确保系统调用返回正确的错误信息。

---

## 错误码定义

```rust
/// Linux 系统错误码
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SysError {
    /// 操作成功 (非错误)
    // SUCCESS = 0,
    
    /// 操作不允许
    EPERM = 1,
    /// 文件或目录不存在
    ENOENT = 2,
    /// 进程不存在
    ESRCH = 3,
    /// 被信号中断
    EINTR = 4,
    /// I/O 错误
    EIO = 5,
    /// 设备或地址不存在
    ENXIO = 6,
    /// 参数列表过长
    E2BIG = 7,
    /// 执行格式错误
    ENOEXEC = 8,
    /// 无效的文件描述符
    EBADF = 9,
    /// 无子进程
    ECHILD = 10,
    /// 资源暂时不可用 (try again)
    EAGAIN = 11,
    /// 内存不足
    ENOMEM = 12,
    /// 权限不足
    EACCES = 13,
    /// 无效地址
    EFAULT = 14,
    /// 需要块设备
    ENOTBLK = 15,
    /// 设备或资源忙
    EBUSY = 16,
    /// 文件已存在
    EEXIST = 17,
    /// 跨设备链接
    EXDEV = 18,
    /// 设备不存在
    ENODEV = 19,
    /// 非目录
    ENOTDIR = 20,
    /// 是目录
    EISDIR = 21,
    /// 无效参数
    EINVAL = 22,
    /// 系统文件表溢出
    ENFILE = 23,
    /// 打开的文件过多
    EMFILE = 24,
    /// 不是 tty
    ENOTTY = 25,
    /// 文本文件正忙
    ETXTBSY = 26,
    /// 文件过大
    EFBIG = 27,
    /// 设备空间不足
    ENOSPC = 28,
    /// 非法 seek
    ESPIPE = 29,
    /// 只读文件系统
    EROFS = 30,
    /// 链接过多
    EMLINK = 31,
    /// 管道断开
    EPIPE = 32,
    /// 数学参数超出函数域
    EDOM = 33,
    /// 结果超出范围
    ERANGE = 34,
    
    // 扩展错误码
    
    /// 资源死锁
    EDEADLK = 35,
    /// 文件名过长
    ENAMETOOLONG = 36,
    /// 无可用锁
    ENOLCK = 37,
    /// 未实现的系统调用
    ENOSYS = 38,
    /// 目录非空
    ENOTEMPTY = 39,
    /// 符号链接层数过多
    ELOOP = 40,
    /// 操作将阻塞 (同 EAGAIN)
    EWOULDBLOCK = 11,
    /// 无消息
    ENOMSG = 42,
    /// 标识符已删除
    EIDRM = 43,
    
    // 网络相关 (预留)
    
    /// 请求的地址不可用
    EADDRNOTAVAIL = 99,
    /// 连接被拒绝
    ECONNREFUSED = 111,
    /// 连接重置
    ECONNRESET = 104,
    /// 连接超时
    ETIMEDOUT = 110,
    
    // 其他
    
    /// 非套接字
    ENOTSOCK = 88,
    /// 协议不支持
    EPROTONOSUPPORT = 93,
    /// 操作不支持
    ENOTSUP = 95,
    /// 地址族不支持
    EAFNOSUPPORT = 97,
    /// 地址已在使用
    EADDRINUSE = 98,
    /// 网络不可达
    ENETUNREACH = 101,
    /// 已连接
    EISCONN = 106,
    /// 未连接
    ENOTCONN = 107,
}

impl SysError {
    /// 获取错误码数值
    pub const fn code(self) -> i32 {
        self as i32
    }
    
    /// 从数值创建错误
    pub fn from_code(code: i32) -> Option<Self> {
        // 使用 match 匹配所有已知错误码
        match code {
            1 => Some(Self::EPERM),
            2 => Some(Self::ENOENT),
            3 => Some(Self::ESRCH),
            // ... 其他
            _ => None,
        }
    }
    
    /// 错误描述
    pub fn message(self) -> &'static str {
        match self {
            Self::EPERM => "Operation not permitted",
            Self::ENOENT => "No such file or directory",
            Self::ESRCH => "No such process",
            Self::EINTR => "Interrupted system call",
            Self::EIO => "I/O error",
            Self::ENXIO => "No such device or address",
            Self::E2BIG => "Argument list too long",
            Self::ENOEXEC => "Exec format error",
            Self::EBADF => "Bad file descriptor",
            Self::ECHILD => "No child processes",
            Self::EAGAIN => "Resource temporarily unavailable",
            Self::ENOMEM => "Out of memory",
            Self::EACCES => "Permission denied",
            Self::EFAULT => "Bad address",
            Self::ENOTBLK => "Block device required",
            Self::EBUSY => "Device or resource busy",
            Self::EEXIST => "File exists",
            Self::EXDEV => "Cross-device link",
            Self::ENODEV => "No such device",
            Self::ENOTDIR => "Not a directory",
            Self::EISDIR => "Is a directory",
            Self::EINVAL => "Invalid argument",
            Self::ENFILE => "File table overflow",
            Self::EMFILE => "Too many open files",
            Self::ENOTTY => "Not a typewriter",
            Self::ETXTBSY => "Text file busy",
            Self::EFBIG => "File too large",
            Self::ENOSPC => "No space left on device",
            Self::ESPIPE => "Illegal seek",
            Self::EROFS => "Read-only file system",
            Self::EMLINK => "Too many links",
            Self::EPIPE => "Broken pipe",
            Self::EDOM => "Math argument out of domain",
            Self::ERANGE => "Math result not representable",
            Self::EDEADLK => "Resource deadlock would occur",
            Self::ENAMETOOLONG => "File name too long",
            Self::ENOLCK => "No record locks available",
            Self::ENOSYS => "Function not implemented",
            Self::ENOTEMPTY => "Directory not empty",
            Self::ELOOP => "Too many symbolic links encountered",
            Self::ENOMSG => "No message of desired type",
            Self::EIDRM => "Identifier removed",
            _ => "Unknown error",
        }
    }
}
```

---

## 结果类型

```rust
/// 系统调用结果
pub type SysResult<T> = Result<T, SysError>;

/// 将 SysResult 转换为返回值
impl<T: Into<usize>> From<SysResult<T>> for isize {
    fn from(result: SysResult<T>) -> isize {
        match result {
            Ok(val) => val.into() as isize,
            Err(err) => -(err.code() as isize),
        }
    }
}
```

---

## 从其他错误类型转换

```rust
/// 从 I/O 错误转换
impl From<IoError> for SysError {
    fn from(err: IoError) -> Self {
        match err {
            IoError::NotFound => Self::ENOENT,
            IoError::PermissionDenied => Self::EACCES,
            IoError::AlreadyExists => Self::EEXIST,
            IoError::NotADirectory => Self::ENOTDIR,
            IoError::IsADirectory => Self::EISDIR,
            IoError::DirectoryNotEmpty => Self::ENOTEMPTY,
            IoError::InvalidInput => Self::EINVAL,
            IoError::InvalidData => Self::EINVAL,
            IoError::WouldBlock => Self::EAGAIN,
            IoError::Interrupted => Self::EINTR,
            IoError::NotSeekable => Self::ESPIPE,
            IoError::ReadOnly => Self::EROFS,
            IoError::NoSpace => Self::ENOSPC,
            IoError::DeviceError => Self::EIO,
            IoError::NotSupported => Self::ENOTSUP,
            _ => Self::EIO,
        }
    }
}

/// 从内存错误转换
impl From<MemError> for SysError {
    fn from(err: MemError) -> Self {
        match err {
            MemError::OutOfMemory => Self::ENOMEM,
            MemError::InvalidAddress => Self::EFAULT,
            MemError::InvalidRange => Self::EINVAL,
            MemError::MapFailed => Self::ENOMEM,
            MemError::UnmapFailed => Self::EINVAL,
        }
    }
}

/// 从进程错误转换
impl From<TaskError> for SysError {
    fn from(err: TaskError) -> Self {
        match err {
            TaskError::NotFound => Self::ESRCH,
            TaskError::NoChildren => Self::ECHILD,
            TaskError::InvalidPid => Self::EINVAL,
            TaskError::ForkFailed => Self::ENOMEM,
            TaskError::ExecFailed => Self::ENOEXEC,
        }
    }
}

/// 从文件描述符错误转换
impl From<FdError> for SysError {
    fn from(err: FdError) -> Self {
        match err {
            FdError::BadFd => Self::EBADF,
            FdError::TooManyOpenFiles => Self::EMFILE,
            FdError::NotReadable => Self::EBADF,
            FdError::NotWritable => Self::EBADF,
        }
    }
}

/// 从路径错误转换
impl From<PathError> for SysError {
    fn from(err: PathError) -> Self {
        match err {
            PathError::TooLong => Self::ENAMETOOLONG,
            PathError::NotAbsolute => Self::EINVAL,
            PathError::InvalidComponent => Self::EINVAL,
            PathError::TooManySymlinks => Self::ELOOP,
        }
    }
}
```

---

## 在 Syscall 中使用

```rust
pub fn sys_openat(dirfd: i32, pathname: usize, flags: u32, mode: u32) -> SysResult<usize> {
    // 读取路径字符串
    let path = read_cstring_from_user(pathname)
        .map_err(|_| SysError::EFAULT)?;
    
    // 解析路径
    let abs_path = resolve_path(dirfd, &path)?;  // 自动转换 PathError -> SysError
    
    // 打开文件
    let file = vfs::open(&abs_path, flags, mode)?;  // 自动转换 IoError -> SysError
    
    // 分配文件描述符
    let fd = current_process()
        .fd_table()
        .insert(file)?;  // 自动转换 FdError -> SysError
    
    Ok(fd as usize)
}
```

---

## 常用错误场景

| 场景 | 错误码 |
|------|--------|
| 文件不存在 | ENOENT |
| 权限不足 | EACCES / EPERM |
| 无效参数 | EINVAL |
| 无效地址 | EFAULT |
| 无效 fd | EBADF |
| 内存不足 | ENOMEM |
| 进程不存在 | ESRCH |
| 无子进程 | ECHILD |
| 操作不支持 | ENOTSUP / ENOSYS |
| 文件已存在 | EEXIST |
| 非目录 | ENOTDIR |
| 是目录 | EISDIR |
| 目录非空 | ENOTEMPTY |
| 设备忙 | EBUSY |
| 资源暂时不可用 | EAGAIN |
| 管道断开 | EPIPE |

---

## 与 C 库兼容性

用户程序通常通过 C 库访问 errno:

```c
// 用户程序
if (open("/nonexistent", O_RDONLY) < 0) {
    // errno 应该是 ENOENT (2)
    perror("open");  // 输出: "open: No such file or directory"
}
```

我们的实现确保:
1. 错误码数值与 Linux 一致
2. 系统调用返回 -errno 作为负数
3. 所有可能的错误路径都返回正确的错误码
