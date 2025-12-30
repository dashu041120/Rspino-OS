//! Process-related syscalls
//!
//! Implements clone, exit, wait, getpid, getppid, etc.

use crate::task::{self, current, Pid, Process, ProcessState, alloc_pid, add_process};
use crate::hal::trap::TrapContext;
use super::{SysError, SysResult};
use alloc::sync::Arc;

/// sys_exit - terminate the current process
pub fn sys_exit(exit_code: i32) -> ! {
    log::info!("Process exiting with code {}", exit_code);
    task::exit_current(exit_code);
}

/// sys_getpid - get process ID
pub fn sys_getpid() -> isize {
    if let Some(proc) = current() {
        proc.pid().0 as isize
    } else {
        // Kernel context, return 0
        0
    }
}

/// sys_getppid - get parent process ID
pub fn sys_getppid() -> isize {
    if let Some(proc) = current() {
        if let Some(parent) = proc.parent() {
            return parent.pid().0 as isize;
        }
    }
    // No parent or no current process
    0
}

/// sys_clone - create a child process
/// This is a simplified implementation that only supports fork-like behavior
pub fn sys_clone(
    _ctx: &mut TrapContext,
    _flags: usize,
    _stack: usize,
    _ptid: usize,
    _tls: usize,
    _ctid: usize,
) -> isize {
    // TODO: Implement proper fork
    // For now, return error
    log::warn!("sys_clone not fully implemented");
    -(SysError::ENOSYS.code() as isize)
}

/// sys_wait4 - wait for child process
pub fn sys_wait4(pid: i32, wstatus: usize, options: i32) -> isize {
    const WNOHANG: i32 = 1;
    
    let current_proc = match current() {
        Some(p) => p,
        None => return -(SysError::ESRCH.code() as isize),
    };
    
    loop {
        // Check for zombie children
        if let Some(child) = current_proc.find_zombie_child(pid) {
            let child_pid = child.pid().0 as isize;
            let exit_code = child.exit_code();
            
            // Write status if pointer is valid
            if wstatus != 0 {
                // Status format: (exit_code << 8) for normal exit
                let status = (exit_code as u32) << 8;
                unsafe {
                    *(wstatus as *mut i32) = status as i32;
                }
            }
            
            // Remove child from our children list
            current_proc.remove_child(child.pid());
            
            return child_pid;
        }
        
        // No zombie children
        if !current_proc.has_children() {
            return -(SysError::ECHILD.code() as isize);
        }
        
        // WNOHANG: don't block
        if options & WNOHANG != 0 {
            return 0;
        }
        
        // Block and wait
        task::block_current();
    }
}

/// sys_sched_yield - yield the processor
pub fn sys_sched_yield() -> isize {
    task::yield_now();
    0
}

/// sys_execve - execute a program
pub fn sys_execve(pathname: usize, argv: usize, envp: usize) -> isize {
    if pathname == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    // Read pathname
    let path = unsafe { read_cstring(pathname) };
    log::debug!("sys_execve: {}", path);
    
    // TODO: Implement actual program loading
    // - Parse ELF
    // - Set up new address space
    // - Set up stack with argv/envp
    // - Jump to program entry
    
    log::warn!("sys_execve not fully implemented");
    -(SysError::ENOENT.code() as isize)
}

/// sys_set_tid_address - set pointer to thread ID
pub fn sys_set_tid_address(_tidptr: usize) -> isize {
    // Return current TID
    sys_getpid()
}

/// Read a C string from user memory
unsafe fn read_cstring(ptr: usize) -> alloc::string::String {
    let mut s = alloc::string::String::new();
    let mut p = ptr as *const u8;
    loop {
        let c = *p;
        if c == 0 {
            break;
        }
        s.push(c as char);
        p = p.add(1);
        if s.len() > 4096 {
            break;
        }
    }
    s
}
