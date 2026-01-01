//! Task (Process) Management
//!
//! Provides process control blocks, scheduling, and process lifecycle management.

pub mod process;
pub mod pid;
pub mod scheduler;
pub mod context;
mod switch;

pub use process::{Process, ProcessState, Pid};
pub use pid::alloc_pid;
pub use scheduler::{add_process, add_process_priority, current, schedule, yield_now, exit_current, block_current};
pub use context::TaskContext;
pub use switch::__switch;

use alloc::sync::Arc;

/// Initialize task subsystem
pub fn init() {
    log::info!("Task subsystem initialized");
}

/// Create the init process (PID 1)
pub fn create_init_process() -> Arc<Process> {
    let pid = alloc_pid();  // Should be 1
    assert!(pid.0 == 1, "Init process should have PID 1");
    
    let init = Process::new(pid);
    log::info!("Created init process (PID {})", pid.0);
    
    init
}
