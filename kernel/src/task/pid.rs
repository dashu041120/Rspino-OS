//! PID allocator
//!
//! Manages process ID allocation.

use core::sync::atomic::{AtomicU32, Ordering};
use super::Pid;

/// Next PID to allocate
static NEXT_PID: AtomicU32 = AtomicU32::new(1);

/// Allocate a new PID
pub fn alloc_pid() -> Pid {
    Pid(NEXT_PID.fetch_add(1, Ordering::Relaxed))
}

/// Get the current highest PID (for debugging)
pub fn current_max_pid() -> u32 {
    NEXT_PID.load(Ordering::Relaxed) - 1
}
