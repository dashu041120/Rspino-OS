//! Logging system using the log crate
//!
//! Provides structured logging with different levels (trace, debug, info, warn, error).

use log::{Level, LevelFilter, Log, Metadata, Record};
use crate::println;

/// Simple kernel logger
struct KernelLogger;

impl Log for KernelLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Trace
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let level_color = match record.level() {
                Level::Error => "\x1b[1;31m",  // Red
                Level::Warn => "\x1b[1;33m",   // Yellow
                Level::Info => "\x1b[1;32m",   // Green
                Level::Debug => "\x1b[1;34m",  // Blue
                Level::Trace => "\x1b[1;90m",  // Gray
            };
            let reset = "\x1b[0m";
            
            println!(
                "[{}{:>5}{}] {}",
                level_color,
                record.level(),
                reset,
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

/// Global logger instance
static LOGGER: KernelLogger = KernelLogger;

/// Initialize the logging system
pub fn init() {
    log::set_logger(&LOGGER)
        .map(|()| log::set_max_level(LevelFilter::Info))
        .expect("Failed to initialize logger");
}
