//! Timer handling for RISC-V 64

use riscv::register::time;
use crate::sbi;

/// Clock frequency (QEMU virt default: 10MHz)
const CLOCK_FREQ: usize = 10_000_000;

/// Time slice in milliseconds
const TIME_SLICE_MS: usize = 10;

/// Ticks per time slice
const TICKS_PER_SLICE: usize = CLOCK_FREQ / 1000 * TIME_SLICE_MS;

/// Get current time in ticks
pub fn get_time() -> usize {
    time::read()
}

/// Get current time in microseconds
pub fn get_time_us() -> usize {
    get_time() * 1_000_000 / CLOCK_FREQ
}

/// Get current time in milliseconds
pub fn get_time_ms() -> usize {
    get_time() * 1000 / CLOCK_FREQ
}

/// Set the next timer interrupt
pub fn set_next_trigger() {
    let next = get_time() + TICKS_PER_SLICE;
    sbi::set_timer(next as u64);
}

/// Handle timer interrupt
pub fn handle_timer_interrupt() {
    set_next_trigger();
    // TODO: Trigger scheduler
}

/// Initialize timer
pub fn init() {
    set_next_trigger();
    // Enable timer interrupt
    unsafe {
        riscv::register::sie::set_stimer();
    }
    log::info!("Timer initialized with {}ms time slice", TIME_SLICE_MS);
}
