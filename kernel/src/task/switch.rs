//! Task Switch
//!
//! Rust interface to the __switch assembly function.

use super::context::TaskContext;

// Include the switch assembly
core::arch::global_asm!(include_str!("switch.S"));

extern "C" {
    /// Switch from current task context to next task context
    /// 
    /// # Safety
    /// Both pointers must be valid TaskContext pointers.
    /// The current task's context will be saved and the next task's restored.
    pub fn __switch(
        current_task_cx_ptr: *mut TaskContext,
        next_task_cx_ptr: *const TaskContext
    );
}
