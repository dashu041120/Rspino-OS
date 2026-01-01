//! Round-Robin Scheduler
//!
//! Simple round-robin scheduler for process management.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use alloc::sync::Arc;
use spin::Mutex;
use core::cell::RefCell;

use super::process::{Process, ProcessState};
use super::Pid;

/// Global scheduler instance
static SCHEDULER: Mutex<Scheduler> = Mutex::new(Scheduler::new());

/// Current running process (per-hart, but we only support single hart for now)
static CURRENT: Mutex<Option<Arc<Process>>> = Mutex::new(None);

/// Scheduler implementation
pub struct Scheduler {
    /// Ready queue
    ready_queue: VecDeque<Arc<Process>>,
    /// Blocked processes (kept alive for waking up)
    blocked_list: Vec<Arc<Process>>,
}

impl Scheduler {
    /// Create a new scheduler
    pub const fn new() -> Self {
        Self {
            ready_queue: VecDeque::new(),
            blocked_list: Vec::new(),
        }
    }
    
    /// Add a process to the ready queue
    pub fn add(&mut self, proc: Arc<Process>) {
        proc.set_state(ProcessState::Ready);
        self.ready_queue.push_back(proc);
    }
    
    /// Add a process to the FRONT of ready queue (priority scheduling)
    pub fn add_priority(&mut self, proc: Arc<Process>) {
        proc.set_state(ProcessState::Ready);
        self.ready_queue.push_front(proc);
    }
    
    /// Pick the next process to run
    pub fn pick_next(&mut self) -> Option<Arc<Process>> {
        self.ready_queue.pop_front()
    }
    
    /// Return a process to the ready queue or blocked list
    pub fn yield_current(&mut self, proc: Arc<Process>) {
        match proc.state() {
            ProcessState::Running => {
                proc.set_state(ProcessState::Ready);
                self.ready_queue.push_back(proc);
            }
            ProcessState::Blocked => {
                // Keep in blocked list so it stays alive
                self.blocked_list.push(proc);
            }
            _ => {
                // Zombie or other - don't add back
            }
        }
    }
    
    /// Unblock a process - remove from blocked list and add to ready queue
    pub fn unblock(&mut self, proc: &Arc<Process>) {
        // Remove from blocked list
        self.blocked_list.retain(|p| p.pid() != proc.pid());
    }
    
    /// Get number of ready processes
    pub fn ready_count(&self) -> usize {
        self.ready_queue.len()
    }
}

/// Add a process to the scheduler
pub fn add_process(proc: Arc<Process>) {
    SCHEDULER.lock().add(proc);
}

/// Add a process to the scheduler with priority (front of queue)
/// Also removes from blocked_list if present
pub fn add_process_priority(proc: Arc<Process>) {
    let mut sched = SCHEDULER.lock();
    sched.unblock(&proc);
    sched.add_priority(proc);
}

/// Get the current running process
pub fn current() -> Option<Arc<Process>> {
    CURRENT.lock().clone()
}

/// Set the current running process
pub fn set_current(proc: Option<Arc<Process>>) {
    *CURRENT.lock() = proc;
}

/// Yield the current process and switch to next
pub fn schedule() {
    {
        let mut scheduler = SCHEDULER.lock();
        // Save current process back to ready queue
        if let Some(current) = CURRENT.lock().take() {
            scheduler.yield_current(current);
        }
    }
    
    loop {
        let next = SCHEDULER.lock().pick_next();
        
        if let Some(next) = next {
            let ctx_ptr = {
                 let ctx = next.context.lock();
                 &*ctx as *const _ as usize
            };
            
            // Get process page table SATP
            let proc_satp = {
                let memory = next.memory.lock();
                if let Some(ref pt) = memory.page_table {
                    pt.satp()
                } else {
                    log::error!("Process {} has no page table! Skipping.", next.pid().0);
                    continue;
                }
            };
            
            next.set_state(ProcessState::Running);
            *CURRENT.lock() = Some(next);
            
            // Switch to process page table
            unsafe {
                riscv::register::satp::write(proc_satp);
                riscv::asm::sfence_vma_all();
                // Set sscratch to TrapContext so __alltraps can save state
                riscv::register::sscratch::write(ctx_ptr);
                crate::hal::trap::__restore(ctx_ptr);
            }
        } else {
            break;
        }
    }
    
    // No more processes in ready queue
    // Check if there are any running or blocked processes that might resume
    // If we had no current process and queue is empty, we can shutdown
    let had_current = CURRENT.lock().is_some();
    
    if !had_current {
        // No current process and empty queue - all processes finished, shutdown
        log::info!("All processes completed. Shutting down...");
        crate::sbi::shutdown(false);
    }
    
    // There might still be blocked processes waiting for something
    // Wait for interrupt and try again
    unsafe { riscv::asm::wfi(); }
    schedule();
}


/// Run all tasks (entry point for scheduler)
pub fn run_tasks() -> ! {
    schedule();
    // If we return from schedule, all processes are done
    log::info!("Scheduler completed. Shutting down...");
    crate::sbi::shutdown(false);
}

/// Yield CPU voluntarily
pub fn yield_now() {
    schedule();
}

/// Exit the current process with an exit code
pub fn exit_current(exit_code: i32) -> ! {
    let current = current().expect("No current process");
    
    // Set exit code and state
    current.set_exit_code(exit_code);
    current.set_state(ProcessState::Zombie);

    // Release memory (page table and frames) to prevent leaks while Zombie
    // We only keep the skeleton (PID, ExitCode, hierarchy)
    {
        let mut memory = current.memory.lock();
        memory.page_table = None;
    }
    
    // Reparent children to init (PID 1)
    // TODO: Implement after init process is created
    
    // Wake up parent if waiting (with priority so it runs next)
    if let Some(parent) = current.parent() {
        if parent.state() == ProcessState::Blocked {
            parent.set_state(ProcessState::Ready);
            add_process_priority(parent);
        }
    }
    
    // Remove from current
    set_current(None);
    
    // Schedule next process
    schedule();
    
    // Should never reach here
    loop {
        unsafe { riscv::asm::wfi(); }
    }
}

/// Block the current process
pub fn block_current() {
    if let Some(current) = current() {
        current.set_state(ProcessState::Blocked);
        // Keep in CURRENT but marked as blocked - schedule() won't yield it back
        // This keeps the Arc alive so child can wake us up
        schedule();
    }
}

/// Wake up a blocked process
pub fn wake_up(proc: Arc<Process>) {
    if proc.state() == ProcessState::Blocked {
        add_process(proc);
    }
}

/// Find a process by PID
pub fn find_process(pid: Pid) -> Option<Arc<Process>> {
    // Search in current
    if let Some(current) = current() {
        if current.pid() == pid {
            return Some(current);
        }
    }
    
    // Search in ready queue
    let scheduler = SCHEDULER.lock();
    for proc in &scheduler.ready_queue {
        if proc.pid() == pid {
            return Some(proc.clone());
        }
    }
    
    None
}
