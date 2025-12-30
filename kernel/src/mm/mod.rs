//! Memory Management
//!
//! Provides physical memory allocation, page table management,
//! and virtual address space management.

pub mod address;
pub mod heap;
pub mod frame;
pub mod config;
pub mod page_table;

pub use address::{PhysAddr, VirtAddr, PAGE_SIZE};
pub use frame::{alloc_frame, dealloc_frame};
pub use page_table::{RootPageTable, PTEFlags, MapError};
pub use config::{phys_to_virt, virt_to_phys};

use spin::Mutex;

/// Global kernel SATP value
pub static mut KERNEL_SATP: usize = 0;

/// Global kernel page table to prevent dropping
pub static KERNEL_PAGE_TABLE: Mutex<Option<RootPageTable>> = Mutex::new(None);

/// Initialize memory management subsystem
pub fn init() {
    // 1. Initialize heap allocator first (for Vec, etc.)
    heap::init_heap();
    log::info!("Heap allocator initialized");
    
    // 2. Print memory layout
    config::print_memory_layout();
    
    // 3. Initialize frame allocator with available memory
    let (start, end) = config::available_memory();
    frame::init(start, end);
    
    // 4. Set up kernel page table
    init_kernel_page_table();
}

/// Initialize kernel page table
fn init_kernel_page_table() {
    let mut page_table = RootPageTable::new().expect("Failed to allocate root page table");
    
    // Map kernel regions
    let (stext, etext) = config::kernel_text();
    let (srodata, erodata) = config::kernel_rodata();
    let (sdata, edata) = config::kernel_data();
    let (sbss, ebss) = config::kernel_bss();
    let (avail_start, avail_end) = config::available_memory();
    
    // Helper to map range
    let mut map_range = |start: PhysAddr, end: PhysAddr, flags: PTEFlags| {
        let start_vpn = start.page_number();
        let end_vpn = end.page_align_up().page_number();
        for vpn in start_vpn..end_vpn {
            let pa = PhysAddr(vpn * PAGE_SIZE);
            let va = config::phys_to_virt(pa);
            if let Err(e) = page_table.map(va, pa, flags) {
                panic!("Failed to map kernel range {:#x}: {:?}", pa.0, e);
            }
        }
    };
    
    // Map .text (RX)
    map_range(stext, etext, PTEFlags::R | PTEFlags::X);
    
    // Map .rodata (R)
    map_range(srodata, erodata, PTEFlags::R);
    
    // Map .data (RW)
    map_range(sdata, edata, PTEFlags::R | PTEFlags::W);
    
    // Map .bss (RW)
    map_range(sbss, ebss, PTEFlags::R | PTEFlags::W);
    
    // Map available memory (RW)
    map_range(avail_start, avail_end, PTEFlags::R | PTEFlags::W);

    // Identity map kernel sections (for safe transition)
    // We need this because we are running at physical addresses when we switch SATP
    for vpn in stext.page_number()..etext.page_align_up().page_number() {
         let pa = PhysAddr(vpn * PAGE_SIZE);
         page_table.map(VirtAddr(pa.0), pa, PTEFlags::R | PTEFlags::X).unwrap();
    }
    for vpn in srodata.page_number()..erodata.page_align_up().page_number() {
         let pa = PhysAddr(vpn * PAGE_SIZE);
         page_table.map(VirtAddr(pa.0), pa, PTEFlags::R).unwrap();
    }
    for vpn in sdata.page_number()..edata.page_align_up().page_number() {
         let pa = PhysAddr(vpn * PAGE_SIZE);
         page_table.map(VirtAddr(pa.0), pa, PTEFlags::R | PTEFlags::W).unwrap();
    }
    for vpn in sbss.page_number()..ebss.page_align_up().page_number() {
         let pa = PhysAddr(vpn * PAGE_SIZE);
         page_table.map(VirtAddr(pa.0), pa, PTEFlags::R | PTEFlags::W).unwrap();
    }

    // Identity map available memory (for DMA/Frame allocator access if using PA directly)
    for vpn in avail_start.page_number()..avail_end.page_align_up().page_number() {
         let pa = PhysAddr(vpn * PAGE_SIZE);
         // Map as RW
         if let Err(e) = page_table.map(VirtAddr(pa.0), pa, PTEFlags::R | PTEFlags::W) {
             // Ignore if already mapped? Or panic?
             // Since map_range mapped it to HIGH address, this maps to LOW address.
             // It should conflict if map() doesn't support multiple VAs for same PA?
             // Page Table is VA->PA. One VA maps to one PA.
             // Multiple VAs can map to same PA.
             // So this is fine.
         }
    }
    
    // Map devices (MMIO) - Identity map for now
    
    // PCI ECAM
    map_mmio_region(&mut page_table, PhysAddr(config::PCI_ECAM_BASE), config::PCI_ECAM_SIZE);
    
    // PCI MMIO
    map_mmio_region(&mut page_table, PhysAddr(config::PCI_MMIO_BASE), config::PCI_MMIO_SIZE);
    
    // VirtIO MMIO (Legacy)
    map_mmio_region(&mut page_table, PhysAddr(config::VIRTIO_MMIO_BASE), config::VIRTIO_MMIO_SIZE * 8);

    // Get SATP before moving
    let satp = page_table.satp();

    // Store in global to prevent Drop (and frame deallocation)
    *KERNEL_PAGE_TABLE.lock() = Some(page_table);

    // Switch to new page table
    unsafe {
        KERNEL_SATP = satp;
        riscv::register::satp::write(KERNEL_SATP);
        riscv::asm::sfence_vma_all();
    }
    
    log::info!("Kernel page table initialized");
}

/// Map a physical range to the same virtual address (identity mapping)
pub fn map_identity(page_table: &mut RootPageTable, start: PhysAddr, end: PhysAddr, flags: PTEFlags) {
    let start_vpn = start.page_number();
    let end_vpn = end.page_align_up().page_number();
    for vpn in start_vpn..end_vpn {
        let pa = PhysAddr(vpn * PAGE_SIZE);
        let va = VirtAddr(pa.0);
        if let Err(e) = page_table.map(va, pa, flags) {
             panic!("Failed to identity map {:#x}: {:?}", pa.0, e);
        }
    }
}

/// Map a MMIO region (identity mapping)
pub fn map_mmio_region(page_table: &mut RootPageTable, start: PhysAddr, size: usize) {
    let start_vpn = start.page_number();
    let end_vpn = (start.0 + size + PAGE_SIZE - 1) / PAGE_SIZE;
    
    for vpn in start_vpn..end_vpn {
        let pa = PhysAddr(vpn * PAGE_SIZE);
        // Map as RW (no X)
        match page_table.map(VirtAddr(pa.0), pa, PTEFlags::R | PTEFlags::W) {
            Ok(_) => {},
            Err(e) => panic!("Failed to map MMIO at {:#x}: {:?}", pa.0, e),
        }
    }
}
