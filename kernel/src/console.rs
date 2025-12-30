//! Console output using SBI
//!
//! Provides print! and println! macros for kernel output.

use core::fmt::{self, Write};
use spin::Mutex;
use crate::sbi;

/// Console writer that uses SBI for output
struct Console;

impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.bytes() {
            sbi::console_putchar(c);
        }
        Ok(())
    }
}

/// Global console instance
static CONSOLE: Mutex<Console> = Mutex::new(Console);

/// Initialize console (no-op for SBI console)
pub fn init() {
    // SBI console doesn't need initialization
}

/// Print to console
pub fn _print(args: fmt::Arguments) {
    CONSOLE.lock().write_fmt(args).unwrap();
}

/// Read a character from console
pub fn getchar() -> Option<u8> {
    let c = sbi::console_getchar();
    if c < 0 {
        None
    } else {
        Some(c as u8)
    }
}

/// Print macro (no newline)
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::console::_print(format_args!($($arg)*)));
}

/// Println macro (with newline)
#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}
