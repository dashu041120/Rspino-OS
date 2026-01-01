//! Miscellaneous syscalls
//!
//! Implements uname, times, gettimeofday, nanosleep, brk, etc.

use crate::hal::timer;
use crate::task::current;
use super::{SysError, SysResult};

/// Utsname structure for uname syscall
#[repr(C)]
struct Utsname {
    sysname: [u8; 65],
    nodename: [u8; 65],
    release: [u8; 65],
    version: [u8; 65],
    machine: [u8; 65],
    domainname: [u8; 65],
}

/// Copy a string into a fixed-size buffer
fn copy_str(dest: &mut [u8], src: &str) {
    let bytes = src.as_bytes();
    let len = bytes.len().min(dest.len() - 1);
    dest[..len].copy_from_slice(&bytes[..len]);
    dest[len] = 0;
}

/// sys_uname - get system information
pub fn sys_uname(buf: usize) -> isize {
    if buf == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let uts = unsafe { &mut *(buf as *mut Utsname) };
    
    copy_str(&mut uts.sysname, "RspinoOS");
    copy_str(&mut uts.nodename, "rspinos");
    copy_str(&mut uts.release, "0.1.0");
    copy_str(&mut uts.version, "#1 SMP");
    copy_str(&mut uts.machine, "riscv64");
    copy_str(&mut uts.domainname, "");
    
    0
}

/// Timespec structure
#[repr(C)]
#[derive(Clone, Copy)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

/// Timeval structure  
#[repr(C)]
struct Timeval {
    tv_sec: i64,
    tv_usec: i64,
}

/// sys_gettimeofday - get current time
pub fn sys_gettimeofday(tv: usize) -> isize {
    if tv == 0 {
        return 0;  // NULL is valid, just return success
    }
    
    let time_us = timer::get_time_us();
    let timeval = unsafe { &mut *(tv as *mut Timeval) };
    
    timeval.tv_sec = (time_us / 1_000_000) as i64;
    timeval.tv_usec = (time_us % 1_000_000) as i64;
    
    0
}

/// sys_nanosleep - high-resolution sleep
pub fn sys_nanosleep(req: usize, rem: usize) -> isize {
    if req == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let ts = unsafe { &*(req as *const Timespec) };
    
    // Calculate total microseconds
    let duration_us = ts.tv_sec as usize * 1_000_000 + (ts.tv_nsec / 1000) as usize;
    let start = timer::get_time_us();
    let target = start + duration_us;
    
    // Busy wait (simple implementation without blocking)
    while timer::get_time_us() < target {
        // Use wfi to reduce CPU usage while waiting
        unsafe { riscv::asm::wfi(); }
    }
    
    // Set remaining time to 0
    if rem != 0 {
        let rem_ts = unsafe { &mut *(rem as *mut Timespec) };
        rem_ts.tv_sec = 0;
        rem_ts.tv_nsec = 0;
    }
    
    0
}

/// Tms structure for times syscall
#[repr(C)]
struct Tms {
    tms_utime: usize,   // user time
    tms_stime: usize,   // system time
    tms_cutime: usize,  // user time of children
    tms_cstime: usize,  // system time of children
}

/// Clock ticks per second
const CLK_TCK: usize = 100;

/// sys_times - get process times
pub fn sys_times(tms_buf: usize) -> isize {
    let ticks = timer::get_time_us() / (1_000_000 / CLK_TCK);
    
    if tms_buf != 0 {
        let tms = unsafe { &mut *(tms_buf as *mut Tms) };
        tms.tms_utime = ticks;
        tms.tms_stime = 0;
        tms.tms_cutime = 0;
        tms.tms_cstime = 0;
    }
    
    ticks as isize
}

/// sys_brk - change data segment size
pub fn sys_brk(new_brk: usize) -> isize {
    // Simple implementation that just returns the current or new brk
    if let Some(proc) = current() {
        let mut memory = proc.memory.lock();
        
        if new_brk == 0 {
            // Query current brk
            return memory.brk.0 as isize;
        }
        
        // TODO: Actually allocate/deallocate memory
        // For now, just update the brk value (no validation)
        memory.brk = crate::mm::VirtAddr(new_brk);
        new_brk as isize
    } else {
        -(SysError::ENOMEM.code() as isize)
    }
}

/// Clock IDs
const CLOCK_REALTIME: i32 = 0;
const CLOCK_MONOTONIC: i32 = 1;

/// sys_clock_gettime - get clock time
pub fn sys_clock_gettime(clock_id: i32, tp: usize) -> isize {
    if tp == 0 {
        return -(SysError::EFAULT.code() as isize);
    }
    
    let time_us = timer::get_time_us();
    let ts = unsafe { &mut *(tp as *mut Timespec) };
    
    ts.tv_sec = (time_us / 1_000_000) as i64;
    ts.tv_nsec = ((time_us % 1_000_000) * 1000) as i64;
    
    0
}

/// Resource limit structure
#[repr(C)]
struct Rlimit {
    rlim_cur: u64,  // Soft limit
    rlim_max: u64,  // Hard limit
}

/// Resource limit types
const RLIMIT_STACK: u32 = 3;
const RLIMIT_NOFILE: u32 = 7;
const RLIMIT_AS: u32 = 9;

/// sys_prlimit64 - get/set resource limits
pub fn sys_prlimit64(_pid: i32, resource: u32, new_limit: usize, old_limit: usize) -> isize {
    // Return old limit if requested
    if old_limit != 0 {
        let rlim = unsafe { &mut *(old_limit as *mut Rlimit) };
        match resource {
            RLIMIT_STACK => {
                rlim.rlim_cur = 8 * 1024 * 1024;  // 8 MB
                rlim.rlim_max = 8 * 1024 * 1024;
            }
            RLIMIT_NOFILE => {
                rlim.rlim_cur = 256;
                rlim.rlim_max = 256;
            }
            RLIMIT_AS => {
                rlim.rlim_cur = u64::MAX;
                rlim.rlim_max = u64::MAX;
            }
            _ => {
                rlim.rlim_cur = u64::MAX;
                rlim.rlim_max = u64::MAX;
            }
        }
    }
    
    // Accept new limit but ignore
    0
}
