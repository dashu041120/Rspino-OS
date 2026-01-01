//! Virtual File System Abstraction
//!
//! Provides traits and types for file operations.

use alloc::string::String;
use alloc::vec::Vec;
use bitflags::bitflags;
use crate::syscall::SysError;

/// File type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileType {
    /// Regular file
    Regular,
    /// Directory
    Directory,
    /// Character device
    CharDevice,
    /// Block device
    BlockDevice,
    /// FIFO (pipe)
    Fifo,
    /// Symbolic link
    Symlink,
    /// Socket
    Socket,
}

bitflags! {
    /// Open flags
    #[derive(Debug, Clone, Copy)]
    pub struct OpenFlags: u32 {
        /// Read only
        const O_RDONLY = 0;
        /// Write only
        const O_WRONLY = 1;
        /// Read and write
        const O_RDWR = 2;
        /// Access mode mask
        const O_ACCMODE = 3;
        /// Create if not exists
        const O_CREAT = 0o100;
        /// Exclusive create
        const O_EXCL = 0o200;
        /// No controlling terminal
        const O_NOCTTY = 0o400;
        /// Truncate to zero length
        const O_TRUNC = 0o1000;
        /// Append mode
        const O_APPEND = 0o2000;
        /// Non-blocking mode
        const O_NONBLOCK = 0o4000;
        /// Synchronous I/O
        const O_DSYNC = 0o10000;
        /// Directory only
        const O_DIRECTORY = 0o200000;
        /// Don't follow symlinks
        const O_NOFOLLOW = 0o400000;
        /// Close on exec
        const O_CLOEXEC = 0o2000000;
    }
}

impl OpenFlags {
    /// Check if readable
    pub fn readable(&self) -> bool {
        let mode = self.bits() & Self::O_ACCMODE.bits();
        mode == 0 || mode == 2
    }
    
    /// Check if writable
    pub fn writable(&self) -> bool {
        let mode = self.bits() & Self::O_ACCMODE.bits();
        mode == 1 || mode == 2
    }
}

/// File metadata/stat structure
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct FileStat {
    /// Device ID
    pub st_dev: u64,
    /// Inode number
    pub st_ino: u64,
    /// File mode
    pub st_mode: u32,
    /// Number of hard links
    pub st_nlink: u32,
    /// User ID
    pub st_uid: u32,
    /// Group ID
    pub st_gid: u32,
    /// Device ID (if special file)
    pub st_rdev: u64,
    /// Padding
    __pad: u64,
    /// File size
    pub st_size: i64,
    /// Block size
    pub st_blksize: i32,
    /// Padding
    __pad2: i32,
    /// Number of blocks
    pub st_blocks: i64,
    /// Access time (seconds)
    pub st_atime_sec: i64,
    /// Access time (nanoseconds)
    pub st_atime_nsec: i64,
    /// Modification time (seconds)
    pub st_mtime_sec: i64,
    /// Modification time (nanoseconds)
    pub st_mtime_nsec: i64,
    /// Status change time (seconds)
    pub st_ctime_sec: i64,
    /// Status change time (nanoseconds)
    pub st_ctime_nsec: i64,
}

impl FileStat {
    pub fn new(file_type: FileType, size: usize, ino: u64) -> Self {
        let mode = match file_type {
            FileType::Regular => 0o100644,    // S_IFREG
            FileType::Directory => 0o040755,  // S_IFDIR
            FileType::CharDevice => 0o020666, // S_IFCHR
            FileType::BlockDevice => 0o060660,// S_IFBLK
            FileType::Fifo => 0o010644,       // S_IFIFO
            FileType::Symlink => 0o120777,    // S_IFLNK
            FileType::Socket => 0o140755,     // S_IFSOCK
        };
        
        Self {
            st_ino: ino,
            st_mode: mode,
            st_nlink: 1,
            st_size: size as i64,
            st_blksize: 4096,
            st_blocks: ((size + 511) / 512) as i64,
            ..Default::default()
        }
    }
}

/// Directory entry
#[repr(C)]
pub struct DirEntry {
    pub d_ino: u64,
    pub d_off: i64,
    pub d_reclen: u16,
    pub d_type: u8,
    // d_name follows (variable length)
}

/// File trait - represents an open file
pub trait File: Send + Sync {
    /// Read from file
    fn read(&self, buf: &mut [u8]) -> Result<usize, SysError>;
    
    /// Write to file
    fn write(&self, buf: &[u8]) -> Result<usize, SysError>;
    
    /// Get file stat
    fn stat(&self) -> Result<FileStat, SysError>;
    
    /// Seek (default: not seekable)
    fn seek(&self, _offset: i64, _whence: i32) -> Result<usize, SysError> {
        Err(SysError::ESPIPE)
    }
    
    /// Read directory entries (default: not a directory)
    fn readdir(&self) -> Result<Vec<(String, FileType, u64)>, SysError> {
        Err(SysError::ENOTDIR)
    }
    
    /// Is readable
    fn readable(&self) -> bool { true }
    
    /// Is writable
    fn writable(&self) -> bool { true }
    
    /// Get file type
    fn file_type(&self) -> FileType { FileType::Regular }
    
    /// Called when fd is duplicated (fork/dup)
    /// Default: no-op, but pipes use this to track reference counts
    fn on_clone(&self) {}
}
