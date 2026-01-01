//! Trap and interrupt handling for RISC-V 64
//!
//! Handles exceptions, interrupts, and system calls from user/kernel mode.

use riscv::register::{
    stvec,
    scause::{self, Trap, Exception, Interrupt},
    stval, sepc,
};

/// Trap context saved on trap entry
#[repr(C)]
#[derive(Debug, Clone)]
pub struct TrapContext {
    /// General purpose registers x0-x31
    /// Note: x0 is always 0, but we save it for alignment
    pub regs: [usize; 32],
    /// Supervisor status register
    pub sstatus: usize,
    /// Supervisor exception program counter
    pub sepc: usize,
    /// Kernel satp (for returning to kernel page table)
    pub kernel_satp: usize,
    /// Kernel stack pointer
    pub kernel_sp: usize,
    /// Trap handler address
    pub trap_handler: usize,
}

/// SPP bit position in sstatus
const SSTATUS_SPP: usize = 1 << 8;
/// SPIE bit position in sstatus
const SSTATUS_SPIE: usize = 1 << 5;

impl TrapContext {
    /// Create a new trap context for user mode
    pub fn new_user(entry: usize, sp: usize, kernel_sp: usize) -> Self {
        // Build sstatus: SPP=0 (user mode), SPIE=1 (enable interrupts after sret)
        let sstatus = SSTATUS_SPIE;  // SPP=0 for user mode, SPIE=1
        
        let mut ctx = Self {
            regs: [0; 32],
            sstatus,
            sepc: entry,
            kernel_satp: 0,
            kernel_sp,
            trap_handler: 0,
        };
        ctx.regs[2] = sp;  // x2 = sp
        ctx
    }
    
    /// Get syscall number (a7)
    pub fn syscall_id(&self) -> usize {
        self.regs[17]  // a7 = x17
    }
    
    /// Get syscall arguments (a0-a5)
    pub fn syscall_args(&self) -> [usize; 6] {
        [
            self.regs[10],  // a0
            self.regs[11],  // a1
            self.regs[12],  // a2
            self.regs[13],  // a3
            self.regs[14],  // a4
            self.regs[15],  // a5
        ]
    }
    
    /// Set return value (a0)
    pub fn set_return_value(&mut self, value: usize) {
        self.regs[10] = value;
    }
    
    /// Set stack pointer (sp)
    pub fn set_sp(&mut self, sp: usize) {
        self.regs[2] = sp;
    }
    
    /// Set program counter
    pub fn set_pc(&mut self, pc: usize) {
        self.sepc = pc;
    }
    
    /// Advance PC past the ecall instruction (4 bytes)
    pub fn advance_pc(&mut self) {
        self.sepc += 4;
    }
}

// Include the assembly trap handler
core::arch::global_asm!(include_str!("../trap.S"));

extern "C" {
    fn __alltraps();
    pub fn __restore(ctx: usize);
}

/// Initialize trap handling
pub fn init() {
    // Set the trap vector to our assembly handler
    unsafe {
        stvec::write(__alltraps as usize, stvec::TrapMode::Direct);
    }
    log::debug!("Trap vector set to __alltraps");
}

/// Trap entry point (called from assembly)
#[no_mangle]
pub extern "C" fn trap_entry(ctx: *mut TrapContext) {
    let scause = scause::read();
    let stval = stval::read();
    
    let context = unsafe { &mut *ctx };
    let sepc = context.sepc;

    // Enable access to user memory (SUM bit) so kernel can read/write user buffers
    // This is required because we are using the user page table (which contains kernel mappings)
    // but the user pages have the U bit set.
    unsafe {
        core::arch::asm!("csrs sstatus, {}", in(reg) 1 << 18);
    }

    match scause.cause() {
        Trap::Interrupt(Interrupt::SupervisorTimer) => {
            // Timer interrupt: schedule next
            super::timer::handle_timer_interrupt();
            // Only yield if we have a current process that's still running (not zombie/blocked)
            if let Some(proc) = crate::task::current() {
                if proc.state() == crate::task::ProcessState::Running {
                    crate::task::yield_now();
                }
            }
        }
        Trap::Interrupt(Interrupt::SupervisorExternal) => {
            // External interrupt (stub)
        }
        Trap::Exception(Exception::UserEnvCall) => {
            // System call
            context.advance_pc(); // Skip ecall
            let should_restore = crate::syscall::handle_syscall(context);
            if !should_restore {
                // exec/exit was called, context was replaced or process exited
                // The syscall handler already called __restore or schedule
                return;
            }
        }
        Trap::Exception(Exception::LoadPageFault) |
        Trap::Exception(Exception::StorePageFault) |
        Trap::Exception(Exception::InstructionPageFault) => {
            log::error!("Page fault at {:#x}, accessing {:#x}", sepc, stval);
            // Kill process
             log::error!("Killing process due to page fault");
             crate::task::exit_current(-1);
        }
        Trap::Exception(Exception::IllegalInstruction) => {
            log::error!("Illegal instruction at {:#x}, instruction={:#x}", sepc, stval);
            crate::task::exit_current(-1);
        }
        _ => {
            log::error!(
                "Unhandled trap: {:?}, sepc={:#x}, stval={:#x}",
                scause.cause(),
                sepc,
                stval
            );
            crate::task::exit_current(-1);
        }
    }
    
    // Verify valid context before restoring
    // If we exited, schedule() was called, which calls __restore on NEW process.
    // If we are here, we are returning to SAME process.
    unsafe { __restore(ctx as usize) };
}

/// Trap return function for TaskContext.goto_trap_return()
/// 
/// When a new task is created and switched to via __switch, execution
/// starts here. This function sets up and restores to user space.
#[no_mangle]
pub extern "C" fn trap_return() -> ! {
    // Get current process and its trap context
    let proc = crate::task::current().expect("trap_return: no current task");
    let ctx = proc.context.lock();
    let ctx_ptr = &*ctx as *const TrapContext as usize;
    
    // Get page table SATP
    let satp = {
        let memory = proc.memory.lock();
        if let Some(ref pt) = memory.page_table {
            pt.satp()
        } else {
            panic!("trap_return: no page table");
        }
    };
    
    // Drop locks before switching
    drop(ctx);
    drop(proc);
    
    // Switch to user page table and restore context
    unsafe {
        riscv::register::satp::write(satp);
        riscv::asm::sfence_vma_all();
        __restore(ctx_ptr);
    }
    
    // Never returns
    unreachable!()
}
