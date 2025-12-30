# RspinoOS - 文件系统设计

## 概述

文件系统负责：
1. 虚拟文件系统 (VFS) 抽象
2. FAT32 文件系统驱动
3. 文件描述符管理
4. 特殊文件 (标准输入输出、管道)

---

## VFS 抽象层

### 文件接口

```rust
pub trait File: Send + Sync {
    /// 读取数据
    fn read(&self, buf: &mut [u8]) -> Result<usize, IoError>;
    
    /// 写入数据
    fn write(&self, buf: &[u8]) -> Result<usize, IoError>;
    
    /// 定位
    fn seek(&self, offset: i64, whence: SeekWhence) -> Result<usize, IoError> {
        Err(IoError::NotSeekable)
    }
    
    /// 获取文件状态
    fn stat(&self) -> Result<Stat, IoError>;
    
    /// 同步到磁盘
    fn sync(&self) -> Result<(), IoError> {
        Ok(())
    }
    
    /// 是否可读
    fn readable(&self) -> bool { true }
    
    /// 是否可写
    fn writable(&self) -> bool { true }
}

pub enum SeekWhence {
    Set,      // SEEK_SET
    Current,  // SEEK_CUR
    End,      // SEEK_END
}
```

### 目录接口

```rust
pub trait Directory: Send + Sync {
    /// 查找子项
    fn lookup(&self, name: &str) -> Result<Inode, IoError>;
    
    /// 创建文件
    fn create(&self, name: &str, mode: FileMode) -> Result<Inode, IoError>;
    
    /// 创建目录
    fn mkdir(&self, name: &str, mode: FileMode) -> Result<Inode, IoError>;
    
    /// 删除项
    fn unlink(&self, name: &str) -> Result<(), IoError>;
    
    /// 读取目录项
    fn readdir(&self) -> Result<Vec<DirEntry>, IoError>;
    
    /// 创建硬链接
    fn link(&self, name: &str, target: &Inode) -> Result<(), IoError>;
}

pub struct DirEntry {
    pub name: String,
    pub inode: u64,
    pub file_type: FileType,
}
```

### Inode

```rust
pub enum Inode {
    File(Arc<dyn File>),
    Dir(Arc<dyn Directory>),
}

impl Inode {
    pub fn as_file(&self) -> Option<&Arc<dyn File>> {
        match self {
            Inode::File(f) => Some(f),
            _ => None,
        }
    }
    
    pub fn as_dir(&self) -> Option<&Arc<dyn Directory>> {
        match self {
            Inode::Dir(d) => Some(d),
            _ => None,
        }
    }
    
    pub fn stat(&self) -> Result<Stat, IoError> {
        match self {
            Inode::File(f) => f.stat(),
            Inode::Dir(d) => d.stat(),
        }
    }
}
```

---

## 文件描述符表

```rust
const FD_MAX: usize = 256;

pub struct FdTable {
    table: [Option<FileDescriptor>; FD_MAX],
}

pub struct FileDescriptor {
    pub file: Arc<dyn File>,
    pub flags: OpenFlags,
    pub offset: AtomicUsize,
}

impl FdTable {
    pub fn new() -> Self {
        Self {
            table: [const { None }; FD_MAX],
        }
    }
    
    /// 创建带标准 IO 的文件描述符表
    pub fn new_with_stdio() -> Self {
        let mut table = Self::new();
        table.table[0] = Some(FileDescriptor::new(STDIN.clone()));
        table.table[1] = Some(FileDescriptor::new(STDOUT.clone()));
        table.table[2] = Some(FileDescriptor::new(STDERR.clone()));
        table
    }
    
    /// 分配新的文件描述符
    pub fn insert(&mut self, file: Arc<dyn File>) -> Result<i32, FdError> {
        for i in 0..FD_MAX {
            if self.table[i].is_none() {
                self.table[i] = Some(FileDescriptor::new(file));
                return Ok(i as i32);
            }
        }
        Err(FdError::TooManyOpenFiles)
    }
    
    /// 获取文件描述符
    pub fn get(&self, fd: i32) -> Result<&FileDescriptor, FdError> {
        if fd < 0 || fd >= FD_MAX as i32 {
            return Err(FdError::BadFd);
        }
        self.table[fd as usize].as_ref().ok_or(FdError::BadFd)
    }
    
    /// 关闭文件描述符
    pub fn close(&mut self, fd: i32) -> Result<(), FdError> {
        if fd < 0 || fd >= FD_MAX as i32 {
            return Err(FdError::BadFd);
        }
        if self.table[fd as usize].take().is_none() {
            return Err(FdError::BadFd);
        }
        Ok(())
    }
    
    /// 复制文件描述符
    pub fn dup(&mut self, old_fd: i32) -> Result<i32, FdError> {
        let file = self.get(old_fd)?.file.clone();
        self.insert(file)
    }
    
    /// 复制到指定位置
    pub fn dup2(&mut self, old_fd: i32, new_fd: i32) -> Result<i32, FdError> {
        if new_fd < 0 || new_fd >= FD_MAX as i32 {
            return Err(FdError::BadFd);
        }
        let file = self.get(old_fd)?.file.clone();
        // 如果 new_fd 已打开，先关闭
        self.table[new_fd as usize] = Some(FileDescriptor::new(file));
        Ok(new_fd)
    }
    
    /// 处理 exec 时的 CLOEXEC
    pub fn handle_cloexec(&mut self) {
        for fd in &mut self.table {
            if let Some(f) = fd {
                if f.flags.contains(OpenFlags::CLOEXEC) {
                    *fd = None;
                }
            }
        }
    }
    
    /// 克隆表 (用于 fork)
    pub fn clone(&self) -> Self {
        let mut new_table = Self::new();
        for i in 0..FD_MAX {
            if let Some(fd) = &self.table[i] {
                new_table.table[i] = Some(fd.clone());
            }
        }
        new_table
    }
}
```

---

## FAT32 文件系统

### 集成第三方库

使用 `rust-fatfs` crate (或类似实现)：

```rust
use fatfs::{FileSystem, FsOptions};

pub struct Fat32Fs {
    inner: FileSystem<BlockDevice>,
}

impl Fat32Fs {
    pub fn new(device: BlockDevice) -> Result<Self, FsError> {
        let fs = FileSystem::new(device, FsOptions::new())?;
        Ok(Self { inner: fs })
    }
    
    pub fn root(&self) -> Fat32Dir {
        Fat32Dir { inner: self.inner.root_dir() }
    }
}
```

### 块设备接口

```rust
pub trait BlockDevice: Send + Sync {
    fn read_block(&self, block_id: usize, buf: &mut [u8]) -> Result<(), IoError>;
    fn write_block(&self, block_id: usize, buf: &[u8]) -> Result<(), IoError>;
    fn block_size(&self) -> usize;
}

// VirtIO 块设备实现
pub struct VirtIOBlock {
    // HAL 层提供
}

impl BlockDevice for VirtIOBlock {
    fn read_block(&self, block_id: usize, buf: &mut [u8]) -> Result<(), IoError> {
        hal::block_read(block_id, buf)
    }
    
    fn write_block(&self, block_id: usize, buf: &[u8]) -> Result<(), IoError> {
        hal::block_write(block_id, buf)
    }
    
    fn block_size(&self) -> usize {
        512
    }
}
```

---

## 路径解析

```rust
const AT_FDCWD: i32 = -100;

/// 解析路径为绝对路径
pub fn resolve_path(dirfd: i32, path: &str) -> Result<String, PathError> {
    if path.starts_with('/') {
        // 绝对路径
        return Ok(normalize_path(path));
    }
    
    // 相对路径
    let base = if dirfd == AT_FDCWD {
        current_process().cwd()
    } else {
        // 从 dirfd 获取目录路径
        let fd = current_process().fd_table().get(dirfd)?;
        fd.file.path()?
    };
    
    Ok(normalize_path(&format!("{}/{}", base, path)))
}

/// 规范化路径 (处理 . 和 ..)
fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    
    for part in path.split('/') {
        match part {
            "" | "." => continue,
            ".." => { parts.pop(); }
            _ => parts.push(part),
        }
    }
    
    format!("/{}", parts.join("/"))
}
```

---

## 挂载点管理

```rust
pub struct MountTable {
    mounts: BTreeMap<String, Arc<dyn FileSystem>>,
}

impl MountTable {
    pub fn new() -> Self {
        Self {
            mounts: BTreeMap::new(),
        }
    }
    
    /// 挂载文件系统
    pub fn mount(&mut self, path: &str, fs: Arc<dyn FileSystem>) -> Result<(), MountError> {
        if self.mounts.contains_key(path) {
            return Err(MountError::AlreadyMounted);
        }
        self.mounts.insert(path.to_string(), fs);
        Ok(())
    }
    
    /// 卸载文件系统
    pub fn umount(&mut self, path: &str) -> Result<(), MountError> {
        self.mounts.remove(path).ok_or(MountError::NotMounted)?;
        Ok(())
    }
    
    /// 查找路径对应的文件系统
    pub fn lookup(&self, path: &str) -> Option<(&str, &Arc<dyn FileSystem>)> {
        // 找最长匹配前缀
        for (mount_point, fs) in self.mounts.iter().rev() {
            if path.starts_with(mount_point) {
                let relative = &path[mount_point.len()..];
                return Some((relative, fs));
            }
        }
        None
    }
}

static MOUNT_TABLE: Mutex<MountTable> = Mutex::new(MountTable::new());
```

---

## 管道

```rust
const PIPE_BUF_SIZE: usize = 4096;

pub struct Pipe {
    buffer: Arc<Mutex<RingBuffer<u8>>>,
    read_end: bool,
}

impl Pipe {
    pub fn new() -> (Arc<PipeRead>, Arc<PipeWrite>) {
        let buffer = Arc::new(Mutex::new(RingBuffer::new(PIPE_BUF_SIZE)));
        let read_end = Arc::new(PipeRead { buffer: buffer.clone() });
        let write_end = Arc::new(PipeWrite { buffer });
        (read_end, write_end)
    }
}

pub struct PipeRead {
    buffer: Arc<Mutex<RingBuffer<u8>>>,
}

impl File for PipeRead {
    fn read(&self, buf: &mut [u8]) -> Result<usize, IoError> {
        loop {
            let mut ring = self.buffer.lock();
            if !ring.is_empty() {
                let n = ring.read(buf);
                return Ok(n);
            }
            // 检查写端是否关闭
            if Arc::strong_count(&self.buffer) == 1 {
                return Ok(0);  // EOF
            }
            drop(ring);
            // 让出 CPU 等待数据
            sched_yield();
        }
    }
    
    fn write(&self, _buf: &[u8]) -> Result<usize, IoError> {
        Err(IoError::NotWritable)
    }
    
    fn stat(&self) -> Result<Stat, IoError> {
        Ok(Stat::pipe())
    }
    
    fn readable(&self) -> bool { true }
    fn writable(&self) -> bool { false }
}

pub struct PipeWrite {
    buffer: Arc<Mutex<RingBuffer<u8>>>,
}

impl File for PipeWrite {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, IoError> {
        Err(IoError::NotReadable)
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, IoError> {
        let mut ring = self.buffer.lock();
        let n = ring.write(buf);
        Ok(n)
    }
    
    fn stat(&self) -> Result<Stat, IoError> {
        Ok(Stat::pipe())
    }
    
    fn readable(&self) -> bool { false }
    fn writable(&self) -> bool { true }
}
```

---

## 标准输入输出

```rust
pub struct Stdin;

impl File for Stdin {
    fn read(&self, buf: &mut [u8]) -> Result<usize, IoError> {
        // 从串口读取
        let n = hal::console_read(buf);
        Ok(n)
    }
    
    fn write(&self, _buf: &[u8]) -> Result<usize, IoError> {
        Err(IoError::NotWritable)
    }
    
    fn stat(&self) -> Result<Stat, IoError> {
        Ok(Stat::char_device())
    }
}

pub struct Stdout;

impl File for Stdout {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, IoError> {
        Err(IoError::NotReadable)
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, IoError> {
        hal::console_write(buf);
        Ok(buf.len())
    }
    
    fn stat(&self) -> Result<Stat, IoError> {
        Ok(Stat::char_device())
    }
}

lazy_static! {
    pub static ref STDIN: Arc<Stdin> = Arc::new(Stdin);
    pub static ref STDOUT: Arc<Stdout> = Arc::new(Stdout);
    pub static ref STDERR: Arc<Stdout> = Arc::new(Stdout);
}
```

---

## 目录读取 (getdents64)

```rust
#[repr(C)]
pub struct LinuxDirent64 {
    pub d_ino: u64,
    pub d_off: i64,
    pub d_reclen: u16,
    pub d_type: u8,
    // d_name 紧随其后
}

pub fn sys_getdents64(fd: i32, buf: usize, buf_size: usize) -> SysResult<usize> {
    let file = current_process().fd_table().get(fd)?;
    let dir = file.file.as_dir().ok_or(SysError::ENOTDIR)?;
    
    let entries = dir.readdir()?;
    let offset = file.offset.load(Ordering::SeqCst);
    
    let mut written = 0;
    
    for (i, entry) in entries.iter().enumerate().skip(offset) {
        let name_bytes = entry.name.as_bytes();
        let reclen = (core::mem::size_of::<LinuxDirent64>() + name_bytes.len() + 1 + 7) & !7;
        
        if written + reclen > buf_size {
            break;
        }
        
        let dirent = LinuxDirent64 {
            d_ino: entry.inode,
            d_off: (i + 1) as i64,
            d_reclen: reclen as u16,
            d_type: entry.file_type.to_dirent_type(),
        };
        
        copy_to_user(buf + written, &dirent)?;
        copy_to_user(buf + written + core::mem::size_of::<LinuxDirent64>(), name_bytes)?;
        copy_to_user(buf + written + core::mem::size_of::<LinuxDirent64>() + name_bytes.len(), &[0u8])?;
        
        file.offset.store(i + 1, Ordering::SeqCst);
        written += reclen;
    }
    
    Ok(written)
}
```

---

## 文件状态 (fstat)

```rust
#[repr(C)]
pub struct Stat {
    pub st_dev: u64,
    pub st_ino: u64,
    pub st_mode: u32,
    pub st_nlink: u32,
    pub st_uid: u32,
    pub st_gid: u32,
    pub st_rdev: u64,
    pub __pad: u64,
    pub st_size: i64,
    pub st_blksize: i32,
    pub __pad2: i32,
    pub st_blocks: i64,
    pub st_atime_sec: i64,
    pub st_atime_nsec: i64,
    pub st_mtime_sec: i64,
    pub st_mtime_nsec: i64,
    pub st_ctime_sec: i64,
    pub st_ctime_nsec: i64,
    pub __unused: [u32; 2],
}

impl Stat {
    pub fn regular_file(size: usize) -> Self {
        Self {
            st_mode: 0o100644,  // regular file
            st_size: size as i64,
            st_blksize: 4096,
            st_blocks: ((size + 511) / 512) as i64,
            ..Default::default()
        }
    }
    
    pub fn directory() -> Self {
        Self {
            st_mode: 0o040755,  // directory
            ..Default::default()
        }
    }
    
    pub fn pipe() -> Self {
        Self {
            st_mode: 0o010644,  // fifo
            ..Default::default()
        }
    }
    
    pub fn char_device() -> Self {
        Self {
            st_mode: 0o020644,  // character device
            ..Default::default()
        }
    }
}
```

---

## 测试计划

### 单元测试
- 文件描述符表操作
- 路径解析
- 管道读写

### 集成测试
- 打开/读写/关闭文件
- 目录操作 (mkdir, readdir)
- 管道进程间通信
