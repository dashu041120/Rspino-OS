//! Process-related syscalls
//!
//! Implements clone, exit, wait, getpid, getppid, etc.

use crate::task::{self, current, Pid, Process, ProcessState, alloc_pid, add_process, add_process_priority};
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
    // No parent (orphaned or init), return 1 (init)
    1
}

/// sys_clone - create a child process
pub fn sys_clone(
    ctx: &mut TrapContext,
    _flags: usize,
    stack: usize,
    _ptid: usize,
    _tls: usize,
    _ctid: usize,
) -> isize {
    let current = current().unwrap();
    
    // Fork process using current context
    let new_proc = match current.fork(ctx) {
        Some(proc) => proc,
        None => return -(SysError::ENOMEM.code() as isize),
    };
    
    // Set child stack if provided
    if stack != 0 {
        new_proc.context.lock().set_sp(stack);
    }
    
    let pid = new_proc.pid();
    
    {
        let ctx = new_proc.context.lock();
        log::info!("sys_clone: parent={} created child={}, child sepc={:#x}, sp={:#x}, a0={}",
            current.pid().0, pid.0, ctx.sepc, ctx.regs[2], ctx.regs[10]);
    }
    
    // Add to scheduler with priority (front of queue) so child runs soon
    add_process_priority(new_proc);
    
    pid.0 as isize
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
/// On success, this function does NOT return - it jumps directly to new process
pub fn sys_execve(ctx: &mut TrapContext, pathname: usize, _argv: usize, _envp: usize) -> isize {
    // Note: argv and envp are currently ignored
    if pathname == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    // Read pathname
    let path = unsafe { read_cstring(pathname) };
    log::info!("sys_execve: {}", path);
    
    // Read file content
    let data = match crate::fs::read_file(&path) {
        Some(data) => data,
        None => {
             log::error!("sys_execve: '{}' not found", path);
             return -(SysError::ENOENT.code() as isize);
        }
    };
    
    // Execute - replaces current process memory and context
    let proc = current().unwrap();
    if proc.exec(&data) {
        // exec() replaced the TrapContext in proc.context
        // Get the new context and restore to it
        let new_ctx = proc.context.lock();
        let new_ctx_ptr = &*new_ctx as *const TrapContext as usize;
        drop(new_ctx); // Release lock before __restore
        
        // Switch to process page table
        let proc_satp = {
            let memory = proc.memory.lock();
            memory.page_table.as_ref().unwrap().satp()
        };
        
        unsafe {
            riscv::register::satp::write(proc_satp);
            riscv::asm::sfence_vma_all();
            riscv::register::sscratch::write(new_ctx_ptr);
            crate::hal::trap::__restore(new_ctx_ptr);
        }
        // Never reaches here
        0
    } else {
        -(SysError::ENOEXEC.code() as isize)
    }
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
