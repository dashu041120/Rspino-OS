//! Standard I/O (stdin, stdout, stderr)
//!
//! Provides basic console I/O for processes.

use alloc::sync::Arc;
use alloc::string::String;
use alloc::vec::Vec;
use super::vfs::{File, FileType, FileStat};
use crate::syscall::SysError;
use crate::sbi;

/// Standard input (keyboard)
pub struct Stdin;

impl File for Stdin {
    fn read(&self, buf: &mut [u8]) -> Result<usize, SysError> {
        let mut count = 0;
        for byte in buf.iter_mut() {
            let c = sbi::console_getchar();
            if c < 0 {
                break;
            }
            *byte = c as u8;
            count += 1;
            
            // Return on newline for line-buffered input
            if c as u8 == b'\n' {
                break;
            }
        }
        Ok(count)
    }
    
    fn write(&self, _buf: &[u8]) -> Result<usize, SysError> {
        Err(SysError::EBADF)
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::CharDevice, 0, 0))
    }
    
    fn readable(&self) -> bool { true }
    fn writable(&self) -> bool { false }
    fn file_type(&self) -> FileType { FileType::CharDevice }
}

/// Standard output (console)
pub struct Stdout;

impl File for Stdout {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, SysError> {
        Err(SysError::EBADF)
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, SysError> {
        for &byte in buf {
            sbi::console_putchar(byte);
        }
        Ok(buf.len())
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::CharDevice, 0, 1))
    }
    
    fn readable(&self) -> bool { false }
    fn writable(&self) -> bool { true }
    fn file_type(&self) -> FileType { FileType::CharDevice }
}

/// Standard error (console)
pub struct Stderr;

impl File for Stderr {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, SysError> {
        Err(SysError::EBADF)
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, SysError> {
        for &byte in buf {
            sbi::console_putchar(byte);
        }
        Ok(buf.len())
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::CharDevice, 0, 2))
    }
    
    fn readable(&self) -> bool { false }
    fn writable(&self) -> bool { true }
    fn file_type(&self) -> FileType { FileType::CharDevice }
}

/// Create standard I/O file handles
pub fn create_stdio() -> (Arc<dyn File>, Arc<dyn File>, Arc<dyn File>) {
    (
        Arc::new(Stdin) as Arc<dyn File>,
        Arc::new(Stdout) as Arc<dyn File>,
        Arc::new(Stderr) as Arc<dyn File>,
    )
}
