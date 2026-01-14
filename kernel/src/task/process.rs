//! Process Control Block (PCB)
//!
//! Defines the core process data structure and its components.

use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use alloc::vec;
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use spin::{Mutex, RwLock};

use crate::mm::{RootPageTable, PhysAddr, VirtAddr};
use crate::hal::trap::TrapContext;
use crate::fs::FdTable;
use super::TaskContext;

/// Process ID type
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pid(pub u32);

impl Pid {
    pub fn as_usize(&self) -> usize {
        self.0 as usize
    }
}

/// Process state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ProcessState {
    /// Ready to run
    Ready = 0,
    /// Currently running
    Running = 1,
    /// Blocked waiting for something
    Blocked = 2,
    /// Exited but not yet waited for
    Zombie = 3,
}

/// Kernel stack for a process
pub struct KernelStack {
    /// Stack memory (allocated on heap)
    data: Vec<u8>,
}

/// Kernel stack size: 64 KB
const KERNEL_STACK_SIZE: usize = 64 * 1024;

impl KernelStack {
    /// Create a new kernel stack
    pub fn new() -> Self {
        Self {
            data: vec![0u8; KERNEL_STACK_SIZE],
        }
    }
    
    /// Get stack top address (stack grows downward)
    pub fn top(&self) -> usize {
        self.data.as_ptr() as usize + KERNEL_STACK_SIZE
    }
    
    /// Get stack bottom address
    pub fn bottom(&self) -> usize {
        self.data.as_ptr() as usize
    }
}

/// Process Control Block
pub struct Process {
    /// Process ID
    pid: Pid,
    /// Parent process (weak reference to avoid cycles)
    parent: RwLock<Option<Weak<Process>>>, //multi readers at the same time
    /// Child processes
    children: Mutex<Vec<Arc<Process>>>,
    /// Process state
    state: AtomicU32,
    /// Exit code (valid when state is Zombie)
    exit_code: AtomicI32,
    /// Current working directory
    cwd: Mutex<String>,
    /// Kernel stack
    pub kstack: KernelStack,
    /// Kernel context (for __switch)
    pub task_cx: Mutex<TaskContext>,
    /// User context (trap context)
    pub context: Mutex<TrapContext>,
    /// Memory management (page table, etc.)
    pub memory: Mutex<ProcessMemory>,
    /// File descriptor table
    pub fd_table: Mutex<FdTable>,
}

/// Process memory management
pub struct ProcessMemory {
    /// Page table
    pub page_table: Option<RootPageTable>,
    /// Program break (heap end)
    pub brk: VirtAddr,
    /// Program break start
    pub brk_start: VirtAddr,
    /// User stack top
    pub user_stack_top: VirtAddr,
}

impl ProcessMemory {
    /// Create empty process memory
    pub fn new() -> Self {
        Self {
            page_table: None,
            brk: VirtAddr(0),
            brk_start: VirtAddr(0),
            user_stack_top: VirtAddr(0),
        }
    }
}

impl Process {
    /// Create a new process with given PID
    pub fn new(pid: Pid) -> Arc<Self> {
        let kstack = KernelStack::new();
        let kstack_top = kstack.top();
        Arc::new(Self {
            pid,
            parent: RwLock::new(None),
            children: Mutex::new(Vec::new()),
            state: AtomicU32::new(ProcessState::Ready as u32),
            exit_code: AtomicI32::new(0),
            cwd: Mutex::new(String::from("/")),
            kstack,
            task_cx: Mutex::new(TaskContext::goto_trap_return(kstack_top)),
            context: Mutex::new(TrapContext::default()),
            memory: Mutex::new(ProcessMemory::new()),
            fd_table: Mutex::new({
                 let (stdin, stdout, stderr) = crate::fs::stdio::create_stdio();
                 FdTable::with_stdio(stdin, stdout, stderr)
            }),
        })
    }
    
    /// Get process ID
    pub fn pid(&self) -> Pid {
        self.pid
    }
    
    /// Get parent process
    pub fn parent(&self) -> Option<Arc<Process>> {
        self.parent.read().as_ref().and_then(|p| p.upgrade())
    }
    
    /// Set parent process
    pub fn set_parent(&self, parent: Weak<Process>) {
        *self.parent.write() = Some(parent);
    }
    
    /// Get current state
    pub fn state(&self) -> ProcessState {
        match self.state.load(Ordering::SeqCst) {
            0 => ProcessState::Ready,
            1 => ProcessState::Running,
            2 => ProcessState::Blocked,
            3 => ProcessState::Zombie,
            _ => ProcessState::Ready,
        }
    }
    
    /// Set process state
    pub fn set_state(&self, state: ProcessState) {
        self.state.store(state as u32, Ordering::SeqCst);
    }
    
    /// Get exit code
    pub fn exit_code(&self) -> i32 {
        self.exit_code.load(Ordering::SeqCst)
    }
    
    /// Set exit code
    pub fn set_exit_code(&self, code: i32) {
        self.exit_code.store(code, Ordering::SeqCst);
    }
    
    /// Get current working directory
    pub fn cwd(&self) -> String {
        self.cwd.lock().clone()
    }
    
    /// Set current working directory
    pub fn set_cwd(&self, path: String) {
        *self.cwd.lock() = path;
    }
    
    /// Get kernel stack top
    pub fn kstack_top(&self) -> usize {
        self.kstack.top()
    }
    
    /// Add a child process
    pub fn add_child(&self, child: Arc<Process>) {
        self.children.lock().push(child);
    }
    
    /// Remove a child by PID
    pub fn remove_child(&self, pid: Pid) -> Option<Arc<Process>> {
        let mut children = self.children.lock();
        if let Some(idx) = children.iter().position(|c| c.pid() == pid) {
            Some(children.remove(idx))
        } else {
            None
        }
    }
    
    /// Find a zombie child
    /// If pid == -1, return any zombie child
    /// Otherwise, return the zombie child with matching pid
    pub fn find_zombie_child(&self, pid: i32) -> Option<Arc<Process>> {
        let children = self.children.lock();
        for child in children.iter() {
            if child.state() == ProcessState::Zombie {
                if pid == -1 || pid as u32 == child.pid().0 {
                    return Some(child.clone());
                }
            }
        }
        None
    }
    
    /// Check if process has any children
    pub fn has_children(&self) -> bool {
        !self.children.lock().is_empty()
    }
    
    /// Get all children (for reparenting)
    pub fn take_children(&self) -> Vec<Arc<Process>> {
        core::mem::take(&mut *self.children.lock())
    }
    /// Execute an ELF program
    pub fn exec(&self, elf_data: &[u8]) -> bool {
        // 1. Parse ELF
        let elf_info = match crate::loader::parse_elf(elf_data) {
            Ok(info) => info,
            Err(e) => {
                log::error!("Failed to parse ELF: {}", e);
                return false;
            }
        };
        
        let mut memory = self.memory.lock();
        
        // 2. Setup Address Space (Page Table)
        let mut page_table = RootPageTable::new().expect("Failed to create page table");
        
        // Map kernel space (identity)
        use crate::mm::{config, map_identity, PTEFlags, PAGE_SIZE, PhysAddr};
        
        // Identity map kernel sections and available memory
        let (stext, etext) = config::kernel_text();
        let (srodata, erodata) = config::kernel_rodata();
        let (sdata, edata) = config::kernel_data();
        let (sbss, ebss) = config::kernel_bss();
        let (avail_start, avail_end) = config::available_memory();

        map_identity(&mut page_table, stext, etext, PTEFlags::R | PTEFlags::X);
        map_identity(&mut page_table, srodata, erodata, PTEFlags::R);
        map_identity(&mut page_table, sdata, edata, PTEFlags::R | PTEFlags::W);
        map_identity(&mut page_table, sbss, ebss, PTEFlags::R | PTEFlags::W);
        // Map all available memory so kernel can access any allocated frame
        map_identity(&mut page_table, avail_start, avail_end, PTEFlags::R | PTEFlags::W);
        
        // Map MMIO
        use crate::mm::map_mmio_region;
        map_mmio_region(&mut page_table, PhysAddr(config::PCI_ECAM_BASE), config::PCI_ECAM_SIZE);
        map_mmio_region(&mut page_table, PhysAddr(config::PCI_MMIO_BASE), config::PCI_MMIO_SIZE);
        map_mmio_region(&mut page_table, PhysAddr(config::VIRTIO_MMIO_BASE), config::VIRTIO_MMIO_SIZE * 8);

        // 3. Map ELF segments
        for section in &elf_info.segments {
            let start_va = section.vaddr;
            let end_va = section.vaddr + section.size;
            

            
            // Allocate frames
            let start_vpn = start_va.page_number();
            let end_vpn = end_va.page_align_up().page_number();
            
            // Map flags
            let mut flags = PTEFlags::U; // User accessible
            if section.flags.readable { flags |= PTEFlags::R; }
            if section.flags.writable { flags |= PTEFlags::W; }
            if section.flags.executable { flags |= PTEFlags::X; }
            
            let mut data_offset = 0;
            for vpn in start_vpn..end_vpn {
                let frame = crate::mm::alloc_frame().expect("Out of memory");
                let pa = frame; // frame is PhysAddr
                
                // Copy data
                if data_offset < section.data.len() {
                    let len = core::cmp::min(PAGE_SIZE, section.data.len() - data_offset);
                    // Copy to physical address directly (since we have identity mapping of RAM)
                    unsafe {
                        let dst = core::slice::from_raw_parts_mut(pa.0 as *mut u8, PAGE_SIZE);
                        dst[..len].copy_from_slice(&section.data[data_offset..data_offset+len]);
                        // Zero rest of page
                        if len < PAGE_SIZE {
                            dst[len..].fill(0);
                        }
                    }
                    data_offset += len;
                } else {
                    // Zero page (bss)
                     unsafe {
                        let dst = core::slice::from_raw_parts_mut(pa.0 as *mut u8, PAGE_SIZE);
                        dst.fill(0);
                    }
                }
                
                // Map
                page_table.map(crate::mm::VirtAddr(vpn * PAGE_SIZE), pa, flags).unwrap();
            }
        }
        
        // 4. Allocate and map User Stack
        // Fixed size stack?
        let stack_top = elf_info.user_stack_top;
        let stack_bottom = stack_top - PAGE_SIZE * 4; // 16KB stack
        

        
        let stack_start_vpn = stack_bottom.page_number();
        let stack_end_vpn = stack_top.page_number();
        

        
        for vpn in stack_start_vpn..stack_end_vpn {
             let frame = crate::mm::alloc_frame().expect("Out of memory for stack");
             let pa = frame;
             // Zero stack
             unsafe {
                let dst = core::slice::from_raw_parts_mut(pa.0 as *mut u8, PAGE_SIZE);
                dst.fill(0);
            }

            page_table.map(crate::mm::VirtAddr(vpn * PAGE_SIZE), pa, PTEFlags::U | PTEFlags::R | PTEFlags::W).unwrap();
        }
        
        // Update memory struct
        memory.page_table = Some(page_table);
        memory.brk = elf_info.brk;
        memory.user_stack_top = elf_info.user_stack_top;
        
        // 5. Setup TrapContext
        // Note: user SP should point INSIDE the mapped stack region
        // Stack pages are [stack_bottom..stack_top), so last mapped byte is at stack_top - 1
        // Set SP to end of highest mapped page (which is stack_top itself since it's page-aligned)
        // Actually, we map VPN [bottom_vpn..top_vpn), so last mapped page ends at top_vpn * PAGE_SIZE
        // Which equals stack_top. So stack_top - 1 is the last valid byte.
        // For RISC-V, SP should be 16-byte aligned. Use stack_top - 16 to be safe.
        let actual_sp = stack_top.0 - 16; // Point just below the unmapped page boundary

        
        let mut context = self.context.lock();
        *context = TrapContext::new_user(
            elf_info.entry.0, 
            actual_sp, 
            self.kstack.top()
        );
        // Important: set trap_handler address for __alltraps to jump to
        context.trap_handler = crate::hal::trap::trap_entry as usize;
        // Important: set kernel_satp (current satp)
        // Since we are identity mapped, we can use current satp? 
        // Or we should use kernel page table satp?
        // Actually, when we trap, we might want to switch to kernel page table?
        // But our kernel runs in identity mapped frames which are ALSO present in user page table.
        // So we can stay on user page table (which contains kernel mappings) or switch.
        // For simplicity, let's keep using the process page table (which includes kernel mappings).
        // So kernel_satp = 0 (don't switch) or same val.
        
        // Actually, let's switch to kernel page table to be safe/clean?
        // But then we need to know the SATP of kernel page table.
        // We can get it from mm/mod.rs? 
        // unsafe { context.kernel_satp = crate::mm::KERNEL_SATP; }
        
        true
    }
    /// Fork the current process
    /// 
    /// Takes `parent_ctx` explicitly to avoid aliasing with the trap handler's mutable reference
    pub fn fork(self: &Arc<Self>, parent_ctx: &TrapContext) -> Option<Arc<Self>> {
        let pid = crate::task::alloc_pid();
        let new_proc = Process::new(pid);
        
        // 1. Clone address space
        {
            let parent_memory = self.memory.lock();
            let mut child_memory = new_proc.memory.lock();
            
            // Clone Page Table
            if let Some(ref pt) = parent_memory.page_table {
                child_memory.page_table = pt.clone_from();
            } else {
                 return None;
            }
            
            // Allow child to return to user space properly
            child_memory.brk = parent_memory.brk;
            child_memory.brk_start = parent_memory.brk_start;
            child_memory.user_stack_top = parent_memory.user_stack_top;
        }
        
        // 2. Clone TrapContext
        {
            // Lock child context
            let mut child_ctx = new_proc.context.lock();
            // Copy from provided parent context
            *child_ctx = parent_ctx.clone();
            
            // Child return value must be 0
            child_ctx.set_return_value(0);
            
            // Set kernel_sp for child (it has its own kstack)
            child_ctx.kernel_sp = new_proc.kstack.top();
        }
        
        // 3. Set parent/child relationship
        new_proc.set_parent(Arc::downgrade(self));
        self.add_child(new_proc.clone());

        // 4. Clone FdTable
        {
            let parent_fds = self.fd_table.lock();
            let mut child_fds = new_proc.fd_table.lock();
            *child_fds = parent_fds.clone_for_fork();
        }
        
        Some(new_proc)
    }
}

impl Default for TrapContext {
    fn default() -> Self {
        Self {
            regs: [0; 32],
            sstatus: 0,
            sepc: 0,
            kernel_satp: 0,
            kernel_sp: 0,
            trap_handler: 0,
        }
    }
}
