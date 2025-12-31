//! System Call Handling
//!
//! Dispatches and handles all system calls from user space.

mod errno;
mod process;
mod misc;
mod fs;
mod mm;
mod signal;

pub use errno::SysError;

use crate::hal::trap::TrapContext;

/// System call result type
pub type SysResult<T> = Result<T, SysError>;

// RISC-V Linux syscall numbers
mod sysno {
    pub const SYS_GETCWD: usize = 17;
    pub const SYS_DUP: usize = 23;
    pub const SYS_DUP3: usize = 24;
    pub const SYS_FCNTL: usize = 25;
    pub const SYS_IOCTL: usize = 29;
    pub const SYS_MKDIRAT: usize = 34;
    pub const SYS_UNLINKAT: usize = 35;
    pub const SYS_LINKAT: usize = 37;
    pub const SYS_UMOUNT2: usize = 39;
    pub const SYS_MOUNT: usize = 40;
    pub const SYS_CHDIR: usize = 49;
    pub const SYS_OPENAT: usize = 56;
    pub const SYS_CLOSE: usize = 57;
    pub const SYS_PIPE2: usize = 59;
    pub const SYS_GETDENTS64: usize = 61;
    pub const SYS_LSEEK: usize = 62;
    pub const SYS_READ: usize = 63;
    pub const SYS_WRITE: usize = 64;
    pub const SYS_READV: usize = 65;
    pub const SYS_WRITEV: usize = 66;
    pub const SYS_FSTAT: usize = 80;
    pub const SYS_EXIT: usize = 93;
    pub const SYS_EXIT_GROUP: usize = 94;
    pub const SYS_SET_TID_ADDRESS: usize = 96;
    pub const SYS_NANOSLEEP: usize = 101;
    pub const SYS_CLOCK_GETTIME: usize = 113;
    pub const SYS_SCHED_YIELD: usize = 124;
    pub const SYS_KILL: usize = 129;
    pub const SYS_RT_SIGACTION: usize = 134;
    pub const SYS_RT_SIGPROCMASK: usize = 135;
    pub const SYS_RT_SIGRETURN: usize = 139;
    pub const SYS_TIMES: usize = 153;
    pub const SYS_UNAME: usize = 160;
    pub const SYS_GETRUSAGE: usize = 165;
    pub const SYS_GETTIMEOFDAY: usize = 169;
    pub const SYS_GETPID: usize = 172;
    pub const SYS_GETPPID: usize = 173;
    pub const SYS_GETUID: usize = 174;
    pub const SYS_GETEUID: usize = 175;
    pub const SYS_GETGID: usize = 176;
    pub const SYS_GETEGID: usize = 177;
    pub const SYS_GETTID: usize = 178;
    pub const SYS_BRK: usize = 214;
    pub const SYS_MUNMAP: usize = 215;
    pub const SYS_MREMAP: usize = 216;
    pub const SYS_CLONE: usize = 220;
    pub const SYS_EXECVE: usize = 221;
    pub const SYS_MMAP: usize = 222;
    pub const SYS_MPROTECT: usize = 226;
    pub const SYS_WAIT4: usize = 260;
    pub const SYS_PRLIMIT64: usize = 261;
}

/// Handle a system call
/// Returns true if we should restore context after syscall (normal case)
/// Returns false if context was replaced (exec) or process exited
pub fn handle_syscall(ctx: &mut TrapContext) -> bool {
    let syscall_id = ctx.syscall_id();
    let args = ctx.syscall_args();
    
    // NOTE: PC advance is done in trap_entry before calling handle_syscall
    
    match syscall_id {
        // ============================================================
        // Process management - special cases that don't return normally
        // ============================================================
        sysno::SYS_EXIT | sysno::SYS_EXIT_GROUP => {
            process::sys_exit(args[0] as i32);
            // Never returns
        }
        sysno::SYS_EXECVE => {
            let result = process::sys_execve(ctx, args[0], args[1], args[2]);
            if result == 0 {
                // exec succeeded, context was replaced, don't restore old context
                return false;
            }
            ctx.set_return_value(result as usize);
            return true;
        }
        _ => {}
    }
    
    let result: isize = match syscall_id {
        // ============================================================
        // Process management
        // ============================================================
        sysno::SYS_EXIT | sysno::SYS_EXIT_GROUP => unreachable!(),
        sysno::SYS_EXECVE => unreachable!(),
        sysno::SYS_GETPID => process::sys_getpid(),
        sysno::SYS_GETPPID => process::sys_getppid(),
        sysno::SYS_GETTID => process::sys_getpid(), // Same as PID for single-threaded
        sysno::SYS_CLONE => process::sys_clone(ctx, args[0], args[1], args[2], args[3], args[4]),
        sysno::SYS_WAIT4 => process::sys_wait4(args[0] as i32, args[1], args[2] as i32),
        sysno::SYS_SCHED_YIELD => process::sys_sched_yield(),
        sysno::SYS_SET_TID_ADDRESS => process::sys_set_tid_address(args[0]),
        
        // ============================================================
        // User/group IDs (simplified)
        // ============================================================
        sysno::SYS_GETUID | sysno::SYS_GETEUID => 0,  // root
        sysno::SYS_GETGID | sysno::SYS_GETEGID => 0,  // root
        
        // ============================================================
        // Memory management
        // ============================================================
        sysno::SYS_BRK => mm::sys_brk(args[0]),
        sysno::SYS_MMAP => mm::sys_mmap(args[0], args[1], args[2] as u32, args[3] as u32, args[4] as i32, args[5]),
        sysno::SYS_MUNMAP => mm::sys_munmap(args[0], args[1]),
        sysno::SYS_MPROTECT => 0,  // Accept but ignore
        sysno::SYS_MREMAP => -(SysError::ENOMEM.code() as isize),
        
        // ============================================================
        // File system
        // ============================================================
        sysno::SYS_GETCWD => fs::sys_getcwd(args[0], args[1]),
        sysno::SYS_CHDIR => fs::sys_chdir(args[0]),
        sysno::SYS_OPENAT => fs::sys_openat(args[0] as i32, args[1], args[2] as u32, args[3] as u32),
        sysno::SYS_CLOSE => fs::sys_close(args[0]),
        sysno::SYS_READ => fs::sys_read(args[0], args[1], args[2]),
        sysno::SYS_WRITE => fs::sys_write(args[0], args[1], args[2]),
        sysno::SYS_FSTAT => fs::sys_fstat(args[0], args[1]),
        sysno::SYS_DUP => fs::sys_dup(args[0]),
        sysno::SYS_DUP3 => fs::sys_dup3(args[0], args[1], args[2] as u32),
        sysno::SYS_PIPE2 => fs::sys_pipe2(args[0], args[1] as u32),
        sysno::SYS_GETDENTS64 => fs::sys_getdents64(args[0], args[1], args[2]),
        sysno::SYS_MKDIRAT => fs::sys_mkdirat(args[0] as i32, args[1], args[2] as u32),
        sysno::SYS_UNLINKAT => fs::sys_unlinkat(args[0] as i32, args[1], args[2] as u32),
        sysno::SYS_LINKAT => fs::sys_linkat(args[0] as i32, args[1], args[2] as i32, args[3], args[4] as u32),
        sysno::SYS_MOUNT => fs::sys_mount(args[0], args[1], args[2], args[3] as u64, args[4]),
        sysno::SYS_UMOUNT2 => fs::sys_umount2(args[0], args[1] as u32),
        sysno::SYS_LSEEK => 0,  // TODO: Implement seek
        sysno::SYS_READV => fs::sys_read(args[0], args[1], args[2]),  // Simplified
        sysno::SYS_WRITEV => fs::sys_write(args[0], args[1], args[2]), // Simplified
        sysno::SYS_FCNTL => 0,  // Accept but ignore
        sysno::SYS_IOCTL => 0,  // Accept but ignore
        
        // ============================================================
        // Signal handling
        // ============================================================
        sysno::SYS_RT_SIGACTION => signal::sys_rt_sigaction(
            args[0] as i32, args[1], args[2], args[3]
        ),
        sysno::SYS_RT_SIGPROCMASK => signal::sys_rt_sigprocmask(
            args[0] as i32, args[1], args[2], args[3]
        ),
        sysno::SYS_RT_SIGRETURN => signal::sys_rt_sigreturn(),
        sysno::SYS_KILL => signal::sys_kill(args[0] as i32, args[1] as i32),
        
        // ============================================================
        // Time
        // ============================================================
        sysno::SYS_GETTIMEOFDAY => misc::sys_gettimeofday(args[0]),
        sysno::SYS_CLOCK_GETTIME => misc::sys_clock_gettime(args[0] as i32, args[1]),
        sysno::SYS_NANOSLEEP => misc::sys_nanosleep(args[0], args[1]),
        sysno::SYS_TIMES => misc::sys_times(args[0]),
        
        // ============================================================
        // Misc
        // ============================================================
        sysno::SYS_UNAME => misc::sys_uname(args[0]),
        sysno::SYS_GETRUSAGE => 0,  // Return success with zeroed structure
        sysno::SYS_PRLIMIT64 => misc::sys_prlimit64(args[0] as i32, args[1] as u32, args[2], args[3]),
        
        // ============================================================
        // Unknown syscall
        // ============================================================
        _ => {
            log::warn!("Unimplemented syscall: {}", syscall_id);
            -(SysError::ENOSYS.code() as isize)
        }
    };
    
    ctx.set_return_value(result as usize);
    true
}

/// Initialize syscall subsystem
pub fn init() {
    log::info!("Syscall subsystem initialized");
}
