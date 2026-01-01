//! Round-Robin Scheduler
//!
//! Simple round-robin scheduler for process management.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use alloc::sync::Arc;
use spin::Mutex;
use lazy_static::*;

use super::process::{Process, ProcessState};
use super::Pid;
use super::context::TaskContext;
use super::switch::__switch;

/// Global scheduler instance
static SCHEDULER: Mutex<Scheduler> = Mutex::new(Scheduler::new());

/// The Processor that manages the current running task and idle context
pub struct Processor {
    /// Current running process
    current: Option<Arc<Process>>,
    /// Context of the idle loop (scheduler loop)
    idle_task_cx: TaskContext,
}

impl Processor {
    pub fn new() -> Self {
        Self {
            current: None,
            idle_task_cx: TaskContext::zero_init(),
        }
    }
    
    fn get_idle_task_cx_ptr(&mut self) -> *mut TaskContext {
        &mut self.idle_task_cx as *mut _
    }
    
    pub fn take_current(&mut self) -> Option<Arc<Process>> {
        self.current.take()
    }
    
    pub fn current(&self) -> Option<Arc<Process>> {
        self.current.as_ref().map(|p| p.clone())
    }
}

lazy_static! {
    pub static ref PROCESSOR: Mutex<Processor> = Mutex::new(Processor::new());
}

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
    PROCESSOR.lock().current()
}

/// Set the current running process (internal helper)
fn set_current(proc: Option<Arc<Process>>) {
    PROCESSOR.lock().current = proc;
}

/// Run all tasks (entry point for scheduler)
/// This is the idle loop that runs on the boot stack
pub fn run_tasks() -> ! {
    loop {
        let mut processor = PROCESSOR.lock();
        let mut scheduler = SCHEDULER.lock();
        
        if let Some(task) = scheduler.pick_next() {
            let idle_task_cx_ptr = processor.get_idle_task_cx_ptr();
            let mut task_inner = task.task_cx.lock();
            let next_task_cx_ptr = &mut *task_inner as *mut TaskContext;
            
            task.set_state(ProcessState::Running);
            processor.current = Some(task.clone());
            
            // Drop locks before switch
            drop(task_inner);
            drop(scheduler);
            drop(processor);
            
            unsafe {
                __switch(idle_task_cx_ptr, next_task_cx_ptr);
            }
            // We return here when the task yields back to idle
        } else {
            // No ready tasks
            drop(scheduler);
            drop(processor);
            
            // Check shutdown condition
            // For now, simpler check: if we have no current task and scheduler is empty?
            // Actually processor.current is None here.
            
            // Wait for interrupt
            unsafe { riscv::asm::wfi(); }
        }
    }
}

/// Switch from current task to idle task (scheduler)
/// This saves current context and restores idle context
pub fn schedule(switched_task_cx_ptr: *mut TaskContext) {
    let mut processor = PROCESSOR.lock();
    let idle_task_cx_ptr = processor.get_idle_task_cx_ptr();
    drop(processor);
    unsafe {
        __switch(switched_task_cx_ptr, idle_task_cx_ptr);
    }
}

/// Yield CPU voluntarily
pub fn yield_now() {
    let task = current().expect("yield_now: no current task");
    let mut task_inner = task.task_cx.lock();
    let task_cx_ptr = &mut *task_inner as *mut TaskContext;
    
    // Add back to ready queue
    task.set_state(ProcessState::Ready);
    SCHEDULER.lock().add(task.clone());
    
    // Release ownership in processor (but keep variable 'task' alive)
    set_current(None);
    
    drop(task_inner);
    schedule(task_cx_ptr);
}

/// Block the current process
pub fn block_current() {
    let task = current().expect("block_current: no current task");
    let mut task_inner = task.task_cx.lock();
    let task_cx_ptr = &mut *task_inner as *mut TaskContext;
    
    // Mark blocked and add to blocked list
    task.set_state(ProcessState::Blocked);
    SCHEDULER.lock().blocked_list.push(task.clone());
    
    // Release from processor
    set_current(None);
    
    drop(task_inner);
    schedule(task_cx_ptr);
}

/// Exit the current process with an exit code
pub fn exit_current(exit_code: i32) -> ! {
    let task = current().expect("exit_current: no current task");
    
    // Set exit code and state
    task.set_exit_code(exit_code);
    task.set_state(ProcessState::Zombie);

    // Release memory (page table and frames) to prevent leaks while Zombie
    {
        let mut memory = task.memory.lock();
        memory.page_table = None;
    }
    
    // Wake up parent if waiting (with priority so it runs next)
    if let Some(parent) = task.parent() {
        // Need to check blocked_list directly? 
        // Or simply unblock it via scheduler which checks blocked_list
        add_process_priority(parent);
    }
    
    let mut task_inner = task.task_cx.lock();
    let task_cx_ptr = &mut *task_inner as *mut TaskContext;
    
    // Release from processor
    set_current(None);
    
    drop(task_inner);
    schedule(task_cx_ptr);
    
    // Should never reach here
    panic!("Unreachable in exit_current");
}

/// Find a process by PID (fix for new structure)
pub fn find_process(pid: Pid) -> Option<Arc<Process>> {
    // Search in current
    if let Some(current) = current() {
        if current.pid() == pid {
            return Some(current);
        }
    }
    
    // Search in scheduler
    let scheduler = SCHEDULER.lock();
    
    // Ready queue
    for proc in &scheduler.ready_queue {
        if proc.pid() == pid {
            return Some(proc.clone());
        }
    }
    
    // Blocked list
    for proc in &scheduler.blocked_list {
         if proc.pid() == pid {
            return Some(proc.clone());
        }
    }
    
    None
}
