//! SBI (Supervisor Binary Interface) calls
//!
//! SBI provides the interface between the supervisor (S-mode kernel)
//! and the machine mode firmware (OpenSBI).

/// SBI return value structure
#[repr(C)]
pub struct SbiRet {
    pub error: isize,
    pub value: usize,
}

/// SBI call wrapper
#[inline(always)]
fn sbi_call(eid: usize, fid: usize, arg0: usize, arg1: usize, arg2: usize) -> SbiRet {
    let error: isize;
    let value: usize;
    
    unsafe {
        core::arch::asm!(
            "ecall",
            inlateout("a0") arg0 => error,
            inlateout("a1") arg1 => value,
            in("a2") arg2,
            in("a6") fid,
            in("a7") eid,
        );
    }
    
    SbiRet { error, value }
}

// Legacy SBI extensions (deprecated but widely supported)
const SBI_SET_TIMER: usize = 0;
const SBI_CONSOLE_PUTCHAR: usize = 1;
const SBI_CONSOLE_GETCHAR: usize = 2;
const SBI_SHUTDOWN: usize = 8;

// Modern SBI extensions
const SBI_EXT_BASE: usize = 0x10;
const SBI_EXT_TIME: usize = 0x54494D45;  // "TIME"
const SBI_EXT_SRST: usize = 0x53525354;  // "SRST"

/// Write a character to the console (legacy)
pub fn console_putchar(c: u8) {
    sbi_call(SBI_CONSOLE_PUTCHAR, 0, c as usize, 0, 0);
}

/// Read a character from the console (legacy)
/// Returns -1 if no character is available
pub fn console_getchar() -> isize {
    sbi_call(SBI_CONSOLE_GETCHAR, 0, 0, 0, 0).error
}

/// Set the timer for the next timer interrupt
pub fn set_timer(stime_value: u64) {
    // Try modern extension first
    let ret = sbi_call(SBI_EXT_TIME, 0, stime_value as usize, 0, 0);
    if ret.error != 0 {
        // Fall back to legacy
        sbi_call(SBI_SET_TIMER, 0, stime_value as usize, 0, 0);
    }
}

/// Shutdown or reboot the system
pub fn shutdown(failure: bool) -> ! {
    // Try modern SRST extension first
    let reason = if failure { 1 } else { 0 };  // 0=shutdown, 1=cold reboot
    let ret = sbi_call(SBI_EXT_SRST, 0, 0, reason, 0);
    
    if ret.error != 0 {
        // Fall back to legacy shutdown
        sbi_call(SBI_SHUTDOWN, 0, 0, 0, 0);
    }
    
    // If shutdown failed, loop forever
    loop {
        unsafe { core::arch::asm!("wfi"); }
    }
}

/// Get SBI specification version
pub fn get_spec_version() -> (usize, usize) {
    let ret = sbi_call(SBI_EXT_BASE, 0, 0, 0, 0);
    let major = (ret.value >> 24) & 0x7F;
    let minor = ret.value & 0xFFFFFF;
    (major, minor)
}
