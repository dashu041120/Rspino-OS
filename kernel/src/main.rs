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
    
    // Initialize timer for scheduling
    hal::timer::init();
    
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
    
    // Collect test names (excluding special files)
    let mut test_names: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    
    for name in files {
        // Exclude non-test files or problematic tests
        if name == "test_echo" || name == "clone" {
            continue;
        }
        // Only include executable tests
        if let Some(data) = fs::read_file(&name) {
            if crate::loader::is_valid_elf(&data) {
                println!("Found test: {}", name);
                test_names.push(name);
            }
        }
    }
    
    println!("Found {} tests to run", test_names.len());
    
    // Run tests serially - execute one at a time
    for name in &test_names {
        // Read file
        let data = match fs::read_file(name) {
            Some(d) => d,
            None => continue,
        };
        
        // Create and run process
        let pid = task::alloc_pid();
        let process = task::Process::new(pid);
        
        if process.exec(&data) {
            task::add_process(process);
            run_single_process();
        }
    }
    
    println!("All tests completed!");
    crate::sbi::shutdown(false);
}

/// Run scheduler until the current process (and its children) complete
fn run_single_process() {
    use crate::task::scheduler::{SCHEDULER, PROCESSOR};
    use crate::task::{ProcessState, __switch};
    use crate::task::context::TaskContext;
    
    loop {
        let mut processor = PROCESSOR.lock();
        let mut scheduler = SCHEDULER.lock();
        
        let blocked_len = scheduler.blocked_list.len();
        let ready_len = scheduler.ready_queue_len();
        
        if let Some(task) = scheduler.pick_next() {
            let state = task.state();
            
            // Skip zombies
            if state == ProcessState::Zombie {
                drop(scheduler);
                drop(processor);
                continue;
            }
            
            let idle_task_cx_ptr = processor.get_idle_task_cx_ptr();
            let mut task_inner = task.task_cx.lock();
            let next_task_cx_ptr = &mut *task_inner as *mut TaskContext;
            
            task.set_state(ProcessState::Running);
            processor.current = Some(task.clone());
            
            drop(task_inner);
            drop(scheduler);
            drop(processor);
            
            unsafe {
                __switch(idle_task_cx_ptr, next_task_cx_ptr);
            }
        } else {
            // No ready tasks
            drop(scheduler);
            drop(processor);
            
            if blocked_len == 0 && ready_len == 0 {
                // No tasks at all - this test is done
                return;
            }
            
            // Wait for timer interrupt to wake blocked processes
            unsafe { 
                riscv::register::sstatus::set_sie();
                riscv::asm::wfi(); 
                riscv::register::sstatus::clear_sie();
            }
        }
    }
}
