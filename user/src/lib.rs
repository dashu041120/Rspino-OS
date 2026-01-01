//! RspinoOS User Library
//!
//! Provides runtime support and system call wrappers for user-space programs.

#![no_std]
#![feature(linkage)]
#![feature(panic_info_message)]
#![feature(alloc_error_handler)]

#[macro_use]
pub mod console;
mod lang_items;
mod syscall;

pub use syscall::*;

extern crate alloc;

use alloc::vec::Vec;
use buddy_system_allocator::LockedHeap;
use core::arch::asm;

// ============================================================================
// Heap Memory Management
// ============================================================================

/// User heap size: 32KB
const USER_HEAP_SIZE: usize = 32 * 1024;

/// Heap storage
static mut HEAP_SPACE: [u8; USER_HEAP_SIZE] = [0; USER_HEAP_SIZE];

/// Global allocator using buddy system
#[global_allocator]
static HEAP_ALLOCATOR: LockedHeap<32> = LockedHeap::empty();

#[alloc_error_handler]
fn alloc_error_handler(layout: core::alloc::Layout) -> ! {
    panic!("Allocation failed: {:?}", layout);
}

/// Initialize the heap allocator
fn init_heap() {
    unsafe {
        HEAP_ALLOCATOR
            .lock()
            .init(HEAP_SPACE.as_ptr() as usize, USER_HEAP_SIZE);
    }
}

// ============================================================================
// Program Entry Point
// ============================================================================

/// Program entry point - called by the kernel
/// Reads argc and argv from the stack, then calls main
#[linkage = "weak"]
#[no_mangle]
#[link_section = ".text.entry"]
pub extern "C" fn _start() -> ! {
    // Read argc and argv from stack (set up by kernel)
    let argc: usize;
    let argv: usize;
    unsafe {
        asm!(
            "ld a0, 0(sp)",      // argc at sp
            "addi a1, sp, 8",    // argv at sp+8
            out("a0") argc,
            out("a1") argv,
        );
    }
    _main_wrapper(argc, argv);
}

/// Main wrapper - initializes runtime and calls user's main
#[linkage = "weak"]
#[no_mangle]
pub extern "C" fn _main_wrapper(argc: usize, argv: usize) -> ! {
    // Initialize heap
    init_heap();
    
    // Parse command line arguments
    let args = parse_args(argc, argv);
    let args_slice: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    
    // Call user's main function
    let exit_code = main(argc, args_slice.as_slice());
    
    // Exit with the return code
    exit(exit_code);
}

/// Parse command line arguments from kernel-provided data
fn parse_args(argc: usize, argv: usize) -> Vec<alloc::string::String> {
    let mut args = Vec::new();
    
    for i in 0..argc {
        let arg_ptr = unsafe {
            *((argv + i * core::mem::size_of::<usize>()) as *const usize)
        };
        
        // Find string length (null-terminated)
        let mut len = 0;
        while unsafe { *((arg_ptr + len) as *const u8) } != 0 {
            len += 1;
        }
        
        // Create string from bytes
        let bytes = unsafe { core::slice::from_raw_parts(arg_ptr as *const u8, len) };
        if let Ok(s) = core::str::from_utf8(bytes) {
            args.push(alloc::string::String::from(s));
        }
    }
    
    args
}

/// Default main function - override this in your program
#[linkage = "weak"]
#[no_mangle]
fn main(_argc: usize, _argv: &[&str]) -> i32 {
    panic!("No main function defined!");
}

// ============================================================================
// File Flags
// ============================================================================

bitflags::bitflags! {
    /// File open flags
    #[derive(Clone, Copy, Debug)]
    pub struct OpenFlags: u32 {
        /// Read only
        const RDONLY = 0;
        /// Write only
        const WRONLY = 1 << 0;
        /// Read and write
        const RDWR = 1 << 1;
        /// Create if not exists
        const CREATE = 1 << 6;
        /// Truncate file
        const TRUNC = 1 << 9;
        /// Append mode
        const APPEND = 1 << 10;
        /// Directory
        const DIRECTORY = 1 << 16;
    }
}
