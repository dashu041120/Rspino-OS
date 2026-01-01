//! System call wrappers for RspinoOS
//!
//! This module provides safe Rust wrappers around raw system calls.

use core::arch::asm;

// ============================================================================
// System Call Numbers (Linux RISC-V ABI)
// ============================================================================

mod sysno {
    pub const GETCWD: usize = 17;
    pub const DUP: usize = 23;
    pub const DUP3: usize = 24;
    pub const MKDIRAT: usize = 34;
    pub const UNLINKAT: usize = 35;
    pub const UMOUNT2: usize = 39;
    pub const MOUNT: usize = 40;
    pub const CHDIR: usize = 49;
    pub const OPENAT: usize = 56;
    pub const CLOSE: usize = 57;
    pub const PIPE2: usize = 59;
    pub const GETDENTS64: usize = 61;
    pub const LSEEK: usize = 62;
    pub const READ: usize = 63;
    pub const WRITE: usize = 64;
    pub const FSTATAT: usize = 79;
    pub const FSTAT: usize = 80;
    pub const EXIT: usize = 93;
    pub const SET_TID_ADDRESS: usize = 96;
    pub const NANOSLEEP: usize = 101;
    pub const CLOCK_GETTIME: usize = 113;
    pub const SCHED_YIELD: usize = 124;
    pub const KILL: usize = 129;
    pub const TIMES: usize = 153;
    pub const UNAME: usize = 160;
    pub const GETTIMEOFDAY: usize = 169;
    pub const GETPID: usize = 172;
    pub const GETPPID: usize = 173;
    pub const GETUID: usize = 174;
    pub const GETEUID: usize = 175;
    pub const GETGID: usize = 176;
    pub const GETEGID: usize = 177;
    pub const GETTID: usize = 178;
    pub const BRK: usize = 214;
    pub const MUNMAP: usize = 215;
    pub const CLONE: usize = 220;
    pub const EXECVE: usize = 221;
    pub const MMAP: usize = 222;
    pub const WAIT4: usize = 260;
}

// ============================================================================
// Raw System Call Interface
// ============================================================================

/// Make a system call with 0-3 arguments
#[inline(always)]
fn syscall3(id: usize, a0: usize, a1: usize, a2: usize) -> isize {
    let ret: isize;
    unsafe {
        asm!(
            "ecall",
            inlateout("a0") a0 => ret,
            in("a1") a1,
            in("a2") a2,
            in("a7") id,
        );
    }
    ret
}

/// Make a system call with 6 arguments
#[inline(always)]
fn syscall6(id: usize, a0: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> isize {
    let ret: isize;
    unsafe {
        asm!(
            "ecall",
            inlateout("a0") a0 => ret,
            in("a1") a1,
            in("a2") a2,
            in("a3") a3,
            in("a4") a4,
            in("a5") a5,
            in("a7") id,
        );
    }
    ret
}

// ============================================================================
// Process Control
// ============================================================================

/// Exit the current process
pub fn exit(code: i32) -> ! {
    syscall3(sysno::EXIT, code as usize, 0, 0);
    unreachable!("exit should not return");
}

/// Fork the current process (via clone syscall)
pub fn fork() -> isize {
    const SIGCHLD: usize = 17;
    syscall3(sysno::CLONE, SIGCHLD, 0, 0)
}

/// Execute a new program
pub fn exec(path: &str, args: &[*const u8], envp: &[*const u8]) -> isize {
    syscall3(
        sysno::EXECVE,
        path.as_ptr() as usize,
        args.as_ptr() as usize,
        envp.as_ptr() as usize,
    )
}

/// Wait for a child process
pub fn waitpid(pid: isize, status: &mut i32) -> isize {
    syscall3(sysno::WAIT4, pid as usize, status as *mut i32 as usize, 0)
}

/// Wait for any child process
pub fn wait(status: &mut i32) -> isize {
    waitpid(-1, status)
}

/// Get current process ID
pub fn getpid() -> isize {
    syscall3(sysno::GETPID, 0, 0, 0)
}

/// Get parent process ID
pub fn getppid() -> isize {
    syscall3(sysno::GETPPID, 0, 0, 0)
}

/// Yield the CPU
pub fn yield_() -> isize {
    syscall3(sysno::SCHED_YIELD, 0, 0, 0)
}

// ============================================================================
// File Operations
// ============================================================================

/// Open a file (via openat with AT_FDCWD)
pub fn open(path: &str, flags: u32) -> isize {
    const AT_FDCWD: isize = -100;
    syscall3(
        sysno::OPENAT,
        AT_FDCWD as usize,
        path.as_ptr() as usize,
        flags as usize,
    )
}

/// Close a file descriptor
pub fn close(fd: usize) -> isize {
    syscall3(sysno::CLOSE, fd, 0, 0)
}

/// Read from a file descriptor
pub fn read(fd: usize, buf: &mut [u8]) -> isize {
    syscall3(sysno::READ, fd, buf.as_mut_ptr() as usize, buf.len())
}

/// Write to a file descriptor
pub fn write(fd: usize, buf: &[u8]) -> isize {
    syscall3(sysno::WRITE, fd, buf.as_ptr() as usize, buf.len())
}

/// Duplicate a file descriptor
pub fn dup(fd: usize) -> isize {
    syscall3(sysno::DUP, fd, 0, 0)
}

/// Duplicate a file descriptor to a specific number
pub fn dup2(oldfd: usize, newfd: usize) -> isize {
    syscall3(sysno::DUP3, oldfd, newfd, 0)
}

/// Create a pipe
pub fn pipe(fds: &mut [i32; 2]) -> isize {
    syscall3(sysno::PIPE2, fds.as_mut_ptr() as usize, 0, 0)
}

/// Get current working directory
pub fn getcwd(buf: &mut [u8]) -> isize {
    syscall3(sysno::GETCWD, buf.as_mut_ptr() as usize, buf.len(), 0)
}

/// Change current working directory
pub fn chdir(path: &str) -> isize {
    syscall3(sysno::CHDIR, path.as_ptr() as usize, 0, 0)
}

/// Create a directory
pub fn mkdir(path: &str, mode: u32) -> isize {
    const AT_FDCWD: isize = -100;
    syscall3(
        sysno::MKDIRAT,
        AT_FDCWD as usize,
        path.as_ptr() as usize,
        mode as usize,
    )
}

/// Remove a file or directory
pub fn unlink(path: &str) -> isize {
    const AT_FDCWD: isize = -100;
    syscall3(
        sysno::UNLINKAT,
        AT_FDCWD as usize,
        path.as_ptr() as usize,
        0,
    )
}

/// Get file status
pub fn fstat(fd: usize, stat: &mut [u8]) -> isize {
    syscall3(sysno::FSTAT, fd, stat.as_mut_ptr() as usize, 0)
}

/// Read directory entries
pub fn getdents64(fd: usize, buf: &mut [u8]) -> isize {
    syscall3(sysno::GETDENTS64, fd, buf.as_mut_ptr() as usize, buf.len())
}

// ============================================================================
// Memory Management
// ============================================================================

/// Change program break
pub fn brk(addr: usize) -> isize {
    syscall3(sysno::BRK, addr, 0, 0)
}

/// Map memory
pub fn mmap(addr: usize, len: usize, prot: usize, flags: usize, fd: isize, offset: usize) -> isize {
    syscall6(sysno::MMAP, addr, len, prot, flags, fd as usize, offset)
}

/// Unmap memory
pub fn munmap(addr: usize, len: usize) -> isize {
    syscall3(sysno::MUNMAP, addr, len, 0)
}

// ============================================================================
// Time Operations
// ============================================================================

/// Sleep for a specified time
pub fn nanosleep(seconds: usize, nanos: usize) -> isize {
    let ts = [seconds, nanos];
    syscall3(sysno::NANOSLEEP, ts.as_ptr() as usize, 0, 0)
}

/// Sleep for milliseconds
pub fn sleep_ms(ms: usize) {
    let secs = ms / 1000;
    let nanos = (ms % 1000) * 1_000_000;
    nanosleep(secs, nanos);
}

/// Get time of day
pub fn gettimeofday(tv: &mut [usize; 2]) -> isize {
    syscall3(sysno::GETTIMEOFDAY, tv.as_mut_ptr() as usize, 0, 0)
}

/// Get process times
pub fn times(tms: &mut [usize; 4]) -> isize {
    syscall3(sysno::TIMES, tms.as_mut_ptr() as usize, 0, 0)
}

// ============================================================================
// System Information
// ============================================================================

/// Get system name
pub fn uname(buf: &mut [u8]) -> isize {
    syscall3(sysno::UNAME, buf.as_mut_ptr() as usize, 0, 0)
}

// ============================================================================
// Filesystem Operations
// ============================================================================

/// Mount a filesystem
pub fn mount(source: &str, target: &str, fstype: &str, flags: usize, data: usize) -> isize {
    syscall6(
        sysno::MOUNT,
        source.as_ptr() as usize,
        target.as_ptr() as usize,
        fstype.as_ptr() as usize,
        flags,
        data,
        0,
    )
}

/// Unmount a filesystem
pub fn umount(target: &str) -> isize {
    syscall3(sysno::UMOUNT2, target.as_ptr() as usize, 0, 0)
}

// ============================================================================
// Console Helpers
// ============================================================================

/// Standard file descriptors
pub const STDIN: usize = 0;
pub const STDOUT: usize = 1;
pub const STDERR: usize = 2;

/// Read a single character from stdin
pub fn getchar() -> Option<u8> {
    let mut buf = [0u8; 1];
    if read(STDIN, &mut buf) == 1 {
        Some(buf[0])
    } else {
        None
    }
}

/// Write a single character to stdout
pub fn putchar(c: u8) {
    write(STDOUT, &[c]);
}
