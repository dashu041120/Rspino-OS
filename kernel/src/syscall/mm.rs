//! Memory-related syscalls
//!
//! Implements brk, mmap, munmap

use crate::task::current;
use crate::mm::{VirtAddr, PAGE_SIZE};
use super::SysError;
use bitflags::bitflags;

bitflags! {
    /// Memory protection flags
    #[derive(Debug, Clone, Copy)]
    pub struct ProtFlags: u32 {
        const PROT_NONE = 0;
        const PROT_READ = 1;
        const PROT_WRITE = 2;
        const PROT_EXEC = 4;
    }
}

bitflags! {
    /// Memory mapping flags
    #[derive(Debug, Clone, Copy)]
    pub struct MapFlags: u32 {
        const MAP_SHARED = 0x01;
        const MAP_PRIVATE = 0x02;
        const MAP_FIXED = 0x10;
        const MAP_ANONYMOUS = 0x20;
    }
}

/// sys_brk - change data segment size
pub fn sys_brk(new_brk: usize) -> isize {
    if let Some(proc) = current() {
        let mut memory = proc.memory.lock();
        
        if new_brk == 0 {
            // Query current brk
            return memory.brk.0 as isize;
        }
        
        let new_brk_addr = VirtAddr(new_brk);
        
        // Validate: new_brk should be >= brk_start
        if new_brk_addr.0 < memory.brk_start.0 {
            return memory.brk.0 as isize;
        }
        
        // TODO: Actually allocate/deallocate memory pages
        // For now, just update the brk value
        memory.brk = new_brk_addr;
        new_brk as isize
    } else {
        -(SysError::ENOMEM.code() as isize)
    }
}

/// sys_mmap - map memory
pub fn sys_mmap(
    addr: usize,
    length: usize,
    prot: u32,
    flags: u32,
    fd: i32,
    offset: usize,
) -> isize {
    let prot = ProtFlags::from_bits_truncate(prot);
    let flags = MapFlags::from_bits_truncate(flags);
    
    log::debug!(
        "sys_mmap: addr={:#x}, len={}, prot={:?}, flags={:?}, fd={}, offset={}",
        addr, length, prot, flags, fd, offset
    );
    
    if length == 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Round up length to page boundary
    let length = (length + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    
    if let Some(proc) = current() {
        let mut memory = proc.memory.lock();
        
        // For anonymous mappings, allocate from after brk
        if flags.contains(MapFlags::MAP_ANONYMOUS) {
            let map_addr = if flags.contains(MapFlags::MAP_FIXED) && addr != 0 {
                VirtAddr(addr)
            } else {
                // Find a suitable address (simple: use after current brk)
                let addr = memory.brk.page_align_up();
                memory.brk = VirtAddr(addr.0 + length);
                addr
            };
            
            // TODO: Actually allocate physical pages and map them
            return map_addr.0 as isize;
        }
        
        // File-backed mapping (not fully implemented)
        if fd >= 0 {
            log::warn!("File-backed mmap not fully implemented");
            // Return a fake address
            let map_addr = memory.brk.page_align_up();
            memory.brk = VirtAddr(map_addr.0 + length);
            return map_addr.0 as isize;
        }
    }
    
    -(SysError::ENOMEM.code() as isize)
}

/// sys_munmap - unmap memory
pub fn sys_munmap(addr: usize, length: usize) -> isize {
    log::debug!("sys_munmap: addr={:#x}, len={}", addr, length);
    
    if addr == 0 || length == 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Check alignment
    if addr % PAGE_SIZE != 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // TODO: Actually unmap the pages
    // For now, just return success
    0
}
