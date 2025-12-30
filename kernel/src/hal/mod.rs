//! Hardware Abstraction Layer (HAL)
//!
//! Provides hardware-specific implementations for RISC-V 64.

pub mod trap;
pub mod timer;

/// Initialize HAL components
pub fn init() {
    // Timer will be initialized when needed
}
