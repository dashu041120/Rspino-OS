//! Panic handler and language items for user programs

use crate::syscall::exit;

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Some(location) = info.location() {
        crate::println!(
            "User panic at {}:{}: {}",
            location.file(),
            location.line(),
            info.message().unwrap_or(&format_args!("unknown"))
        );
    } else {
        crate::println!("User panic: {}", info.message().unwrap_or(&format_args!("unknown")));
    }
    exit(-1);
}
