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
    
    if length == 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Round up length to page boundary
    let length = (length + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    
    if let Some(proc) = current() {
        let mut memory = proc.memory.lock();
        
        // Determine target address
        let target_addr = if flags.contains(MapFlags::MAP_FIXED) && addr != 0 {
            VirtAddr(addr)
        } else {
            // Find a suitable address (simple: use after current brk)
            let addr = memory.brk.page_align_up();
            memory.brk = VirtAddr(addr.0 + length);
            addr
        };
        
        let start_vpn = target_addr.page_number();
        let end_vpn = start_vpn + length / PAGE_SIZE;
        
        // Convert PROT flags to PTE flags
        let mut pte_flags = crate::mm::PTEFlags::U; // User accessible
        if prot.contains(ProtFlags::PROT_READ) { pte_flags |= crate::mm::PTEFlags::R; }
        if prot.contains(ProtFlags::PROT_WRITE) { pte_flags |= crate::mm::PTEFlags::W; }
        if prot.contains(ProtFlags::PROT_EXEC) { pte_flags |= crate::mm::PTEFlags::X; }
        
        // File backed?
        let file_opt = if !flags.contains(MapFlags::MAP_ANONYMOUS) && fd >= 0 {
            let binding = proc.fd_table.lock();
            if let Some(desc) = binding.get(fd as usize) {
                Some(desc.file.clone())
            } else {
                return -(SysError::EBADF.code() as isize);
            }
        } else {
            None
        };
        
        for vpn in start_vpn..end_vpn {
             // Allocate frame
             let frame = match crate::mm::alloc_frame() {
                 Some(f) => f,
                 None => return -(SysError::ENOMEM.code() as isize),
             };
             
             // Map it
             let va = VirtAddr(vpn * PAGE_SIZE);
             if let Some(pt) = memory.page_table.as_mut() {
                 if let Err(_) = pt.map(va, frame, pte_flags) {
                     crate::mm::dealloc_frame(frame);
                     return -(SysError::ENOMEM.code() as isize);
                 }
             } else {
                 crate::mm::dealloc_frame(frame);
                 return -(SysError::EFAULT.code() as isize);
             }
             
             // Initialize content
             let kernel_va = crate::mm::phys_to_virt(frame);
             let slice = unsafe { core::slice::from_raw_parts_mut(kernel_va.0 as *mut u8, PAGE_SIZE) };
             
             // Zero the page first
             unsafe { core::ptr::write_bytes(slice.as_mut_ptr(), 0, PAGE_SIZE); }
             
             if let Some(ref file) = file_opt {
                 // Calculate file offset for this page
                 let file_offset = offset + (vpn - start_vpn) * PAGE_SIZE;
                 
                 // Seek to position and read
                 const SEEK_SET: i32 = 0;
                 if file.seek(file_offset as i64, SEEK_SET).is_ok() {
                     let _ = file.read(slice);
                 }
             }
        }

        return target_addr.0 as isize;
    }
    
    -(SysError::ENOMEM.code() as isize)
}

/// sys_munmap - unmap memory
pub fn sys_munmap(addr: usize, length: usize) -> isize {
    log::debug!("sys_munmap: addr={:#x}, len={}", addr, length);
    
    if addr == 0 || length == 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    if addr % PAGE_SIZE != 0 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    let length = (length + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    
    if let Some(proc) = current() {
        let mut memory = proc.memory.lock();
        let start_vpn = VirtAddr(addr).page_number();
        let end_vpn = start_vpn + length / PAGE_SIZE; // Fixed calculation
        
        for vpn in start_vpn..end_vpn {
             let va = VirtAddr(vpn * PAGE_SIZE);
             if let Some(pt) = memory.page_table.as_mut() {
                 if let Ok(pa) = pt.unmap(va) {
                     crate::mm::dealloc_frame(pa);
                 }
             }
        }
    }
    
    0
}
