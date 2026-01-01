//! Task Context
//!
//! Defines the context for kernel-level task switching.

use crate::hal::trap::trap_return;

/// Task Context for kernel-level context switch
/// This saves the callee-saved registers that need to be preserved
/// across function calls (including __switch).
#[repr(C)]
pub struct TaskContext {
    /// Return address (ra) - where to continue after switch
    ra: usize,
    /// Stack pointer (sp) - kernel stack position
    sp: usize,
    /// Callee-saved registers s0-s11
    s: [usize; 12],
}

impl TaskContext {
    /// Create a zero-initialized context
    pub const fn zero_init() -> Self {
        Self {
            ra: 0,
            sp: 0,
            s: [0; 12],
        }
    }
    
    /// Create a context that will jump to trap_return when switched to
    /// This is used for new tasks so they enter user space properly
    pub fn goto_trap_return(kstack_top: usize) -> Self {
        Self {
            ra: trap_return as usize,
            sp: kstack_top,
            s: [0; 12],
        }
    }
}
