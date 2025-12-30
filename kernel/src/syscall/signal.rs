//! Signal-related syscalls
//!
//! Implements rt_sigaction, rt_sigprocmask, kill, etc.

use super::SysError;
use crate::task::current;
use bitflags::bitflags;

/// Signal number type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signal(pub u8);

// Common signals
pub const SIGHUP: Signal = Signal(1);
pub const SIGINT: Signal = Signal(2);
pub const SIGQUIT: Signal = Signal(3);
pub const SIGILL: Signal = Signal(4);
pub const SIGABRT: Signal = Signal(6);
pub const SIGFPE: Signal = Signal(8);
pub const SIGKILL: Signal = Signal(9);
pub const SIGSEGV: Signal = Signal(11);
pub const SIGPIPE: Signal = Signal(13);
pub const SIGALRM: Signal = Signal(14);
pub const SIGTERM: Signal = Signal(15);
pub const SIGCHLD: Signal = Signal(17);
pub const SIGCONT: Signal = Signal(18);
pub const SIGSTOP: Signal = Signal(19);
pub const SIGTSTP: Signal = Signal(20);

/// Signal set (bitmask for 64 signals)
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SigSet(pub u64);

impl SigSet {
    pub fn empty() -> Self {
        Self(0)
    }
    
    pub fn add(&mut self, sig: Signal) {
        if sig.0 > 0 && sig.0 <= 64 {
            self.0 |= 1u64 << (sig.0 - 1);
        }
    }
    
    pub fn remove(&mut self, sig: Signal) {
        if sig.0 > 0 && sig.0 <= 64 {
            self.0 &= !(1u64 << (sig.0 - 1));
        }
    }
    
    pub fn contains(&self, sig: Signal) -> bool {
        if sig.0 > 0 && sig.0 <= 64 {
            (self.0 & (1u64 << (sig.0 - 1))) != 0
        } else {
            false
        }
    }
}

/// Signal action structure (matches Linux sigaction)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SigAction {
    /// Handler address (SIG_DFL=0, SIG_IGN=1, or handler address)
    pub sa_handler: usize,
    /// Flags
    pub sa_flags: u64,
    /// Restorer function
    pub sa_restorer: usize,
    /// Signal mask during handler
    pub sa_mask: SigSet,
}

impl Default for SigAction {
    fn default() -> Self {
        Self {
            sa_handler: 0,  // SIG_DFL
            sa_flags: 0,
            sa_restorer: 0,
            sa_mask: SigSet::empty(),
        }
    }
}

/// Signal handler type
pub const SIG_DFL: usize = 0;
pub const SIG_IGN: usize = 1;

/// Sigprocmask how values
pub const SIG_BLOCK: i32 = 0;
pub const SIG_UNBLOCK: i32 = 1;
pub const SIG_SETMASK: i32 = 2;

/// sys_rt_sigaction - set signal handler
pub fn sys_rt_sigaction(
    sig: i32,
    act: usize,
    oldact: usize,
    sigsetsize: usize,
) -> isize {
    if sigsetsize != 8 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    let signal = Signal(sig as u8);
    
    // SIGKILL and SIGSTOP cannot be caught
    if signal == SIGKILL || signal == SIGSTOP {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Return old action if requested
    if oldact != 0 {
        unsafe {
            *(oldact as *mut SigAction) = SigAction::default();
        }
    }
    
    // Set new action (ignored for now)
    if act != 0 {
        let _new_act = unsafe { *(act as *const SigAction) };
        // TODO: Store signal handler
    }
    
    0
}

/// sys_rt_sigprocmask - change signal mask
pub fn sys_rt_sigprocmask(
    how: i32,
    set: usize,
    oldset: usize,
    sigsetsize: usize,
) -> isize {
    if sigsetsize != 8 {
        return -(SysError::EINVAL.code() as isize);
    }
    
    // Return old mask if requested
    if oldset != 0 {
        unsafe {
            *(oldset as *mut SigSet) = SigSet::empty();
        }
    }
    
    // Update mask (ignored for now)
    if set != 0 {
        let _new_set = unsafe { *(set as *const SigSet) };
        match how {
            SIG_BLOCK | SIG_UNBLOCK | SIG_SETMASK => {
                // TODO: Actually update signal mask
            }
            _ => return -(SysError::EINVAL.code() as isize),
        }
    }
    
    0
}

/// sys_kill - send signal to process
pub fn sys_kill(pid: i32, sig: i32) -> isize {
    let signal = Signal(sig as u8);
    
    log::debug!("sys_kill: pid={}, sig={}", pid, sig);
    
    // Signal 0: just check if process exists
    if sig == 0 {
        // TODO: Check if process exists
        return 0;
    }
    
    // TODO: Actually send signal to process
    0
}

/// sys_rt_sigreturn - return from signal handler
pub fn sys_rt_sigreturn() -> isize {
    // TODO: Restore context from signal stack
    0
}

/// sys_sigaltstack - set alternate signal stack
pub fn sys_sigaltstack(_ss: usize, _old_ss: usize) -> isize {
    // Stub: accept but ignore
    0
}
