//! File-related syscalls
//!
//! Implements open, close, read, write, fstat, etc.

use crate::task::current;
use crate::fs::{FdTable, FileDescriptor, File, FileStat, OpenFlags};
use crate::fs::stdio::{Stdin, Stdout, Stderr};
use super::{SysError, SysResult};
use alloc::sync::Arc;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

// Shared file descriptor table removed. Use current().fd_table.

/// sys_getcwd - get current working directory
pub fn sys_getcwd(buf: usize, size: usize) -> isize {
    if buf == 0 || size == 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Current working directory (simplified: always "/")
    let cwd = "/";
    let cwd_bytes = cwd.as_bytes();
    
    if size < cwd_bytes.len() + 1 {
        return -(SysError::ERANGE.code() as isize);
    }
    
    // Copy to user buffer
    unsafe {
        let buf_ptr = buf as *mut u8;
        core::ptr::copy_nonoverlapping(cwd_bytes.as_ptr(), buf_ptr, cwd_bytes.len());
        *buf_ptr.add(cwd_bytes.len()) = 0;  // Null terminate
    }
    
    buf as isize
}

/// sys_chdir - change current directory
pub fn sys_chdir(path: usize) -> isize {
    if path == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    // Read path string (simplified)
    let path_str = unsafe { read_cstring(path) };
    if path_str.is_empty() {
        return -(SysError::ENOENT.code() as isize);
    }
    
    // For now, accept any path (no actual directory checking)
    log::debug!("sys_chdir: {}", path_str);
    
    0
}

/// sys_openat - open file relative to directory fd
pub fn sys_openat(dirfd: i32, pathname: usize, flags: u32, _mode: u32) -> isize {
    if pathname == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let path = unsafe { read_cstring(pathname) };
    let flags_val = OpenFlags::from_bits_truncate(flags);
    
    log::debug!("sys_openat: dirfd={}, path={}, raw_flags={:#x}, flags={:?}", dirfd, path, flags, flags_val);
    
    match crate::fs::fat32::open_file(&path, flags_val) {
        Ok(file) => {
             let proc = current().unwrap();
             let mut table = proc.fd_table.lock();
             match table.alloc(FileDescriptor::new(file)) {
                 Some(fd) => fd as isize,
                 None => -(SysError::EMFILE.code() as isize)
             }
        },
        Err(e) => {
            log::error!("sys_openat failed: {:?}", e);
            -(e.code() as isize)
        }
    }
}

/// sys_close - close a file descriptor
pub fn sys_close(fd: usize) -> isize {
    let proc = current().unwrap();
    let mut table = proc.fd_table.lock();
    if table.close(fd) {
        0
    } else {
        -(SysError::EBADF.code() as isize)
    }
}

/// sys_read - read from file descriptor
pub fn sys_read(fd: usize, buf: usize, count: usize) -> isize {
    if buf == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let proc = current().unwrap();
    let table = proc.fd_table.lock();
    let file_desc = match table.get(fd) {
        Some(fd) => fd,
        None => return -(SysError::EBADF.code() as isize),
    };
    
    if !file_desc.file.readable() {
        return -(SysError::EBADF.code() as isize);
    }
    
    let buf_slice = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, count) };
    
    match file_desc.file.read(buf_slice) {
        Ok(n) => n as isize,
        Err(e) => -(e.code() as isize),
    }
}

/// sys_write - write to file descriptor
pub fn sys_write(fd: usize, buf: usize, count: usize) -> isize {
    if buf == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let proc = current().unwrap();
    let table = proc.fd_table.lock();
    let file_desc = match table.get(fd) {
        Some(fd) => fd,
        None => return -(SysError::EBADF.code() as isize),
    };
    
    if !file_desc.file.writable() {
        return -(SysError::EBADF.code() as isize);
    }
    
    let buf_slice = unsafe { core::slice::from_raw_parts(buf as *const u8, count) };
    
    match file_desc.file.write(buf_slice) {
        Ok(n) => n as isize,
        Err(e) => -(e.code() as isize),
    }
}

/// sys_fstat - get file status
pub fn sys_fstat(fd: usize, statbuf: usize) -> isize {
    if statbuf == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let proc = current().unwrap();
    let table = proc.fd_table.lock();
    let file_desc = match table.get(fd) {
        Some(fd) => fd,
        None => return -(SysError::EBADF.code() as isize),
    };
    
    match file_desc.file.stat() {
        Ok(stat) => {
            unsafe {
                *(statbuf as *mut FileStat) = stat;
            }
            0
        }
        Err(e) => -(e.code() as isize),
    }
}

/// sys_dup - duplicate file descriptor
pub fn sys_dup(oldfd: usize) -> isize {
    let proc = current().unwrap();
    let mut table = proc.fd_table.lock();
    match table.dup(oldfd) {
        Some(newfd) => newfd as isize,
        None => -(SysError::EBADF.code() as isize),
    }
}

/// sys_dup3 - duplicate file descriptor to specific fd
pub fn sys_dup3(oldfd: usize, newfd: usize, _flags: u32) -> isize {
    if oldfd == newfd {
        return -(SysError::EINVAL.code() as isize);
    }
    
    let proc = current().unwrap();
    let mut table = proc.fd_table.lock();
    match table.dup2(oldfd, newfd) {
        Some(fd) => fd as isize,
        None => -(SysError::EBADF.code() as isize),
    }
}

/// sys_pipe2 - create a pipe
pub fn sys_pipe2(pipefd: usize, _flags: u32) -> isize {
    if pipefd == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    // Create pipe
    let (read_end, write_end) = create_pipe();
    
    let proc = current().unwrap();
    let mut table = proc.fd_table.lock();
    let read_fd = match table.alloc(FileDescriptor::new(read_end)) {
        Some(fd) => fd,
        None => return -(SysError::EMFILE.code() as isize),
    };
    
    let write_fd = match table.alloc(FileDescriptor::new(write_end)) {
        Some(fd) => fd,
        None => {
            table.close(read_fd);
            return -(SysError::EMFILE.code() as isize);
        }
    };
    
    // Write fds to user buffer
    unsafe {
        let fds = pipefd as *mut i32;
        *fds = read_fd as i32;
        *fds.add(1) = write_fd as i32;
    }
    
    0
}

/// sys_getdents64 - get directory entries
pub fn sys_getdents64(fd: usize, dirp: usize, count: usize) -> isize {
    if dirp == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let proc = current().unwrap();
    let table = proc.fd_table.lock();
    let file_desc = match table.get(fd) {
        Some(fd) => fd,
        None => return -(SysError::EBADF.code() as isize),
    };
    
    // TODO: Implement directory reading
    // For now, return 0 (end of directory)
    0
}

/// sys_mkdirat - create directory
pub fn sys_mkdirat(_dirfd: i32, pathname: usize, _mode: u32) -> isize {
    if pathname == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let path = unsafe { read_cstring(pathname) };
    log::debug!("sys_mkdirat: {}", path);
    
    match crate::fs::fat32::create_dir(&path) {
        Ok(_) => 0,
        Err(e) => -(e.code() as isize),
    }
}

/// sys_unlinkat - delete file or directory
pub fn sys_unlinkat(_dirfd: i32, pathname: usize, _flags: u32) -> isize {
    if pathname == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let path = unsafe { read_cstring(pathname) };
    log::debug!("sys_unlinkat: {}", path);
    
    match crate::fs::fat32::remove_file(&path) {
        Ok(_) => 0,
        Err(e) => -(e.code() as isize),
    }
}

/// sys_linkat - create hard link
pub fn sys_linkat(_olddirfd: i32, oldpath: usize, _newdirfd: i32, newpath: usize, _flags: u32) -> isize {
    if oldpath == 0 || newpath == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    // TODO: Implement hard link creation
    0
}

/// sys_mount - mount filesystem
pub fn sys_mount(source: usize, target: usize, fstype: usize, _flags: u64, _data: usize) -> isize {
    let source_str = if source != 0 { unsafe { read_cstring(source) } } else { String::new() };
    let target_str = if target != 0 { unsafe { read_cstring(target) } } else { return -(SysError::EFAULT.code() as isize) };
    let fstype_str = if fstype != 0 { unsafe { read_cstring(fstype) } } else { String::new() };
    
    log::debug!("sys_mount: {} -> {} (type: {})", source_str, target_str, fstype_str);
    
    // Accept mount but don't actually do anything
    0
}

/// sys_umount2 - unmount filesystem
pub fn sys_umount2(target: usize, _flags: u32) -> isize {
    if target == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let target_str = unsafe { read_cstring(target) };
    log::debug!("sys_umount2: {}", target_str);
    
    0
}

// ============================================================================
// Helper functions
// ============================================================================

/// Read a C string from user memory
unsafe fn read_cstring(ptr: usize) -> String {
    let mut s = String::new();
    let mut p = ptr as *const u8;
    loop {
        let c = *p;
        if c == 0 {
            break;
        }
        s.push(c as char);
        p = p.add(1);
        
        // Safety limit
        if s.len() > 4096 {
            break;
        }
    }
    s
}

// ============================================================================
// Pipe implementation
// ============================================================================

use alloc::collections::VecDeque;
use crate::fs::vfs::FileType;

/// Pipe buffer size
const PIPE_BUF_SIZE: usize = 4096;

/// Pipe ring buffer
struct PipeBuffer {
    buffer: VecDeque<u8>,
    closed_write: bool,
    closed_read: bool,
}

impl PipeBuffer {
    fn new() -> Self {
        Self {
            buffer: VecDeque::with_capacity(PIPE_BUF_SIZE),
            closed_write: false,
            closed_read: false,
        }
    }
}

/// Shared pipe state
struct PipeState {
    inner: Mutex<PipeBuffer>,
}

/// Read end of pipe
struct PipeReader {
    state: Arc<PipeState>,
}

impl File for PipeReader {
    fn read(&self, buf: &mut [u8]) -> Result<usize, SysError> {
        let mut inner = self.state.inner.lock();
        
        if inner.buffer.is_empty() {
            if inner.closed_write {
                return Ok(0);  // EOF
            }
            // Would block (simplified: return 0)
            return Ok(0);
        }
        
        let mut count = 0;
        for byte in buf.iter_mut() {
            if let Some(b) = inner.buffer.pop_front() {
                *byte = b;
                count += 1;
            } else {
                break;
            }
        }
        
        Ok(count)
    }
    
    fn write(&self, _buf: &[u8]) -> Result<usize, SysError> {
        Err(SysError::EBADF)
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::Fifo, 0, 0))
    }
    
    fn readable(&self) -> bool { true }
    fn writable(&self) -> bool { false }
    fn file_type(&self) -> FileType { FileType::Fifo }
}

/// Write end of pipe
struct PipeWriter {
    state: Arc<PipeState>,
}

impl File for PipeWriter {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, SysError> {
        Err(SysError::EBADF)
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, SysError> {
        let mut inner = self.state.inner.lock();
        
        if inner.closed_read {
            return Err(SysError::EPIPE);
        }
        
        let space = PIPE_BUF_SIZE - inner.buffer.len();
        let to_write = buf.len().min(space);
        
        for &byte in &buf[..to_write] {
            inner.buffer.push_back(byte);
        }
        
        Ok(to_write)
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::Fifo, 0, 0))
    }
    
    fn readable(&self) -> bool { false }
    fn writable(&self) -> bool { true }
    fn file_type(&self) -> FileType { FileType::Fifo }
}

/// Create a new pipe
fn create_pipe() -> (Arc<dyn File>, Arc<dyn File>) {
    let state = Arc::new(PipeState {
        inner: Mutex::new(PipeBuffer::new()),
    });
    
    (
        Arc::new(PipeReader { state: state.clone() }) as Arc<dyn File>,
        Arc::new(PipeWriter { state }) as Arc<dyn File>,
    )
}
