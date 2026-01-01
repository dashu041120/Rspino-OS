//! Init Process for RspinoOS
//!
//! This is the first user process. It runs all the syscall tests
//! from the SD card sequentially.

#![no_std]
#![no_main]

#[macro_use]
extern crate user_lib;

use user_lib::{fork, exec, waitpid, yield_, exit};

/// List of syscall tests to run
const TESTS: &[&str] = &[
    "brk\0",
    "chdir\0",
    "clone\0",
    "close\0",
    "dup\0",
    "dup2\0",
    "execve\0",
    "exit\0",
    "fork\0",
    "fstat\0",
    "getcwd\0",
    "getdents\0",
    "getpid\0",
    "getppid\0",
    "gettimeofday\0",
    "mkdir_\0",
    "mmap\0",
    "mount\0",
    "munmap\0",
    "open\0",
    "openat\0",
    "pipe\0",
    "read\0",
    "sleep\0",
    "times\0",
    "umount\0",
    "uname\0",
    "unlink\0",
    "wait\0",
    "waitpid\0",
    "write\0",
    "yield\0",
];

#[no_mangle]
fn main(_argc: usize, _argv: &[&str]) -> i32 {
    println!("========================================");
    println!("RspinoOS Init Process");
    println!("Running {} syscall tests...", TESTS.len());
    println!("========================================");

    let mut passed = 0;
    let mut failed = 0;

    for test_name in TESTS {
        println!("\n>>> Running test: {}", &test_name[..test_name.len()-1]);
        
        let pid = fork();
        if pid == 0 {
            // Child process: execute the test
            let args = [test_name.as_ptr(), core::ptr::null()];
            let envp = [core::ptr::null()];
            let ret = exec(test_name, &args, &envp);
            
            // If exec returns, it failed
            println!("exec failed for {}: {}", test_name, ret);
            exit(-1);
        } else if pid > 0 {
            // Parent process: wait for child
            let mut exit_code: i32 = 0;
            loop {
                let ret = waitpid(pid, &mut exit_code);
                if ret == pid {
                    // Child exited
                    if exit_code == 0 {
                        println!("<<< Test {} PASSED", &test_name[..test_name.len()-1]);
                        passed += 1;
                    } else {
                        println!("<<< Test {} FAILED (code={})", &test_name[..test_name.len()-1], exit_code);
                        failed += 1;
                    }
                    break;
                } else if ret == -10 {
                    // ECHILD - no child
                    println!("<<< Test {} - no child", &test_name[..test_name.len()-1]);
                    failed += 1;
                    break;
                } else {
                    // Wait again
                    yield_();
                }
            }
        } else {
            println!("fork failed for {}: {}", test_name, pid);
            failed += 1;
        }
    }

    println!("\n========================================");
    println!("Test Results: {} passed, {} failed", passed, failed);
    println!("========================================");

    0
}
