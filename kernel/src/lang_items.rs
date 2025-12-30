//! Panic handler and other language items required for no_std

use core::panic::PanicInfo;
use crate::sbi;
use crate::println;

/// Panic handler - called when the kernel panics
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // Print panic message
    if let Some(location) = info.location() {
        println!(
            "\n\x1b[1;31mKERNEL PANIC\x1b[0m at {}:{}",
            location.file(),
            location.line(),
        );
    }
    println!("\x1b[1;31m{}\x1b[0m", info);
    
    // Shutdown the system
    sbi::shutdown(true);
}

/// Allocation error handler
#[alloc_error_handler]
fn alloc_error(layout: core::alloc::Layout) -> ! {
    panic!("Allocation error: {:?}", layout);
}

/// Required for compiler-builtins
#[no_mangle]
pub extern "C" fn abort() -> ! {
    panic!("abort() called");
}
