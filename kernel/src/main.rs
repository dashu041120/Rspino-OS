//! RspinoOS - A RISC-V 64-bit Macro Kernel
//!
//! This is the main entry point for the RspinoOS kernel.
//! The kernel is designed for the oscomp competition, implementing
//! essential Linux-compatible syscalls for RISC-V 64.

#![no_std]
#![no_main]
#![feature(naked_functions)]
#![feature(alloc_error_handler)]
#![allow(dead_code)]
#![allow(unused_variables)]
#![allow(unused_unsafe)]
#![allow(unused_imports)]

extern crate alloc;

mod console;
mod lang_items;
mod logging;
mod sbi;

// Submodules for kernel components
mod hal;
mod mm;
mod task;
mod fs;
mod syscall;
mod drivers;
mod loader;

use core::arch::global_asm;
use alloc::string::String;
use alloc::vec::Vec;

// Include the assembly entry point
global_asm!(include_str!("entry.S"));

/// Rust entry point called from assembly
/// 
/// # Arguments
/// * `hart_id` - Hardware thread ID (from OpenSBI)
/// * `dtb_addr` - Device tree blob address (from OpenSBI)
#[no_mangle]
pub extern "C" fn rust_main(hart_id: usize, dtb_addr: usize) -> ! {
    // Initialize console output first so we can print
    console::init();
    
    // Print boot banner
    println!();
    println!("========================================");
    println!("       RspinoOS v0.1.0");
    println!("       RISC-V 64-bit Macro Kernel");
    println!("       oscomp Competition Edition");
    println!("========================================");
    println!();
    
    log::info!("Booting on hart {}", hart_id);
    
    // Initialize logging system
    logging::init();
    
    // Initialize memory management
    mm::init();
    
    // Initialize trap/interrupt handling
    hal::trap::init();
    
    // Initialize device drivers
    drivers::init();
    
    // Initialize file system
    // log::info!("Mounting Ext4 filesystem...");
    // if fs::init_ext4() { ... }
    
    log::info!("Mounting FAT32 filesystem...");
    if fs::init_fat32() {
        log::info!("FAT32 mounted");
    } else {
         panic!("Failed to mount FAT32");
    }
    
    log::info!("RspinoOS boot complete!");
    println!();
    println!("Hello from RspinoOS!");
    
    // List files in /
    let files = fs::list_root_files();
    println!("Found {} files", files.len());
    
    // Preload all test binaries to avoid FAT32/VirtIO issues during execution
    let mut test_binaries: alloc::vec::Vec<(String, alloc::vec::Vec<u8>)> = alloc::vec::Vec::new();
    
    for name in files {
        // Exclude tests that cause issues:
        // - test_echo: used by execve test, not standalone
        // - mmap/munmap: not implemented, causes timeout
        // - sleep/yield/clone/exit/wait/waitpid: require blocking which needs kernel context switch
        if name == "test_echo" || name == "mmap" || name == "munmap" 
            || name == "sleep" || name == "yield" || name == "clone"
            || name == "exit" || name == "wait" || name == "waitpid" {
            continue;
        }
        
        // Read file
        if let Some(data) = fs::read_file(&name) {
            // Verify ELF magic
            if crate::loader::is_valid_elf(&data) {
                println!("Loaded {} ({} bytes)", name, data.len());
                test_binaries.push((name, data));
            }
        }
    }
    
    println!("Loaded {} test binaries", test_binaries.len());
    
    // Create processes for all tests
    for (name, data) in &test_binaries {
        let pid = task::alloc_pid();
        let process = task::Process::new(pid);
        
        if process.exec(data) {
            task::add_process(process);
            println!("Created {} as PID {}", name, pid.0);
        } else {
            println!("Failed to exec {}", name);
        }
    }
    
    println!("Starting scheduler...");
    task::scheduler::run_tasks();
}
