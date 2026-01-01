//! File Descriptor Table
//!
//! Manages file descriptors for each process.

use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;
use super::vfs::File;

/// Maximum number of open files per process
pub const MAX_FD: usize = 256;

/// File descriptor entry
#[derive(Clone)]
pub struct FileDescriptor {
    /// File object
    pub file: Arc<dyn File>,
    /// Close on exec flag
    pub cloexec: bool,
}

impl FileDescriptor {
    /// Create a new file descriptor
    pub fn new(file: Arc<dyn File>) -> Self {
        Self {
            file,
            cloexec: false,
        }
    }
    
    /// Create with cloexec flag
    pub fn with_cloexec(file: Arc<dyn File>, cloexec: bool) -> Self {
        Self { file, cloexec }
    }
}

/// File descriptor table for a process
pub struct FdTable {
    /// File descriptors (index = fd number)
    fds: Vec<Option<FileDescriptor>>,
}

impl FdTable {
    /// Create a new empty file descriptor table
    pub fn new() -> Self {
        // Pre-allocate with capacity for stdin/stdout/stderr
        let mut fds = Vec::with_capacity(MAX_FD);
        fds.resize(3, None);
        
        Self { fds }
    }
    
    /// Create with standard I/O already set up
    pub fn with_stdio(stdin: Arc<dyn File>, stdout: Arc<dyn File>, stderr: Arc<dyn File>) -> Self {
        let mut table = Self::new();
        table.fds[0] = Some(FileDescriptor::new(stdin));
        table.fds[1] = Some(FileDescriptor::new(stdout));
        table.fds[2] = Some(FileDescriptor::new(stderr));
        table
    }
    
    /// Allocate a new file descriptor
    pub fn alloc(&mut self, fd: FileDescriptor) -> Option<usize> {
        // Find first free slot
        for i in 0..self.fds.len() {
            if self.fds[i].is_none() {
                self.fds[i] = Some(fd);
                return Some(i);
            }
        }
        
        // Expand table if possible
        if self.fds.len() < MAX_FD {
            let fd_num = self.fds.len();
            self.fds.push(Some(fd));
            return Some(fd_num);
        }
        
        None
    }
    
    /// Allocate at a specific fd number
    pub fn alloc_at(&mut self, fd_num: usize, fd: FileDescriptor) -> bool {
        if fd_num >= MAX_FD {
            return false;
        }
        
        // Expand if needed
        while self.fds.len() <= fd_num {
            self.fds.push(None);
        }
        
        self.fds[fd_num] = Some(fd);
        true
    }
    
    /// Get a file descriptor
    pub fn get(&self, fd: usize) -> Option<&FileDescriptor> {
        self.fds.get(fd).and_then(|f| f.as_ref())
    }
    
    /// Get a mutable file descriptor
    pub fn get_mut(&mut self, fd: usize) -> Option<&mut FileDescriptor> {
        self.fds.get_mut(fd).and_then(|f| f.as_mut())
    }
    
    /// Close a file descriptor
    pub fn close(&mut self, fd: usize) -> bool {
        if fd < self.fds.len() {
            if self.fds[fd].is_some() {
                self.fds[fd] = None;
                return true;
            }
        }
        false
    }
    
    /// Duplicate a file descriptor
    pub fn dup(&mut self, old_fd: usize) -> Option<usize> {
        let fd = self.get(old_fd)?.clone();
        self.alloc(fd)
    }
    
    /// Duplicate to a specific fd number
    pub fn dup2(&mut self, old_fd: usize, new_fd: usize) -> Option<usize> {
        if old_fd == new_fd {
            // Check if old_fd is valid
            self.get(old_fd)?;
            return Some(new_fd);
        }
        
        let fd = self.get(old_fd)?.clone();
        
        // Close new_fd if open
        self.close(new_fd);
        
        // Allocate at new_fd
        if self.alloc_at(new_fd, fd) {
            Some(new_fd)
        } else {
            None
        }
    }
    
    /// Close all fds marked with CLOEXEC
    pub fn close_on_exec(&mut self) {
        for fd in &mut self.fds {
            if let Some(ref f) = fd {
                if f.cloexec {
                    *fd = None;
                }
            }
        }
    }
    
    /// Clone the fd table (for fork)
    pub fn clone_for_fork(&self) -> Self {
        // Clone each fd and call on_clone to update reference counts
        let mut new_fds = Vec::with_capacity(self.fds.len());
        for fd_opt in &self.fds {
            if let Some(fd) = fd_opt {
                // Notify the file that it's being cloned
                fd.file.on_clone();
                new_fds.push(Some(fd.clone()));
            } else {
                new_fds.push(None);
            }
        }
        Self { fds: new_fds }
    }
}

impl Default for FdTable {
    fn default() -> Self {
        Self::new()
    }
}
