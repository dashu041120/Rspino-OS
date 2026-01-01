//! Memory configuration and layout
//!
//! Defines memory regions and constants for the QEMU virt platform.

use super::address::{PhysAddr, VirtAddr, PAGE_SIZE};

// ============================================================================
// Physical Memory Layout (QEMU virt)
// ============================================================================

/// Physical memory start (after OpenSBI: 0x80000000 + 2MB)
pub const MEMORY_START: usize = 0x8020_0000;

/// Physical memory end (128 MB total DRAM, starts at 0x80000000)
pub const MEMORY_END: usize = 0x8800_0000;

/// Kernel load address
pub const KERNEL_BASE: usize = 0x8020_0000;

/// PCI ECAM Base
pub const PCI_ECAM_BASE: usize = 0x3000_0000;
/// PCI ECAM Size
pub const PCI_ECAM_SIZE: usize = 0x1000_0000; // 256MB

/// PCI MMIO Base
pub const PCI_MMIO_BASE: usize = 0x4000_0000;
/// PCI MMIO Size
pub const PCI_MMIO_SIZE: usize = 0x4000_0000; // 1GB

/// VirtIO MMIO Base (legacy)
pub const VIRTIO_MMIO_BASE: usize = 0x1000_1000;
/// VirtIO MMIO Size
pub const VIRTIO_MMIO_SIZE: usize = 0x1000;

// Symbols from linker script
extern "C" {
    fn skernel();
    fn ekernel();
    fn stext();
    fn etext();
    fn srodata();
    fn erodata();
    fn sdata();
    fn edata();
    fn sbss();
    fn ebss();
    fn boot_stack();
    fn boot_stack_top();
}

/// Get kernel text section range
pub fn kernel_text() -> (PhysAddr, PhysAddr) {
    (PhysAddr(stext as usize), PhysAddr(etext as usize))
}

/// Get kernel rodata section range
pub fn kernel_rodata() -> (PhysAddr, PhysAddr) {
    (PhysAddr(srodata as usize), PhysAddr(erodata as usize))
}

/// Get kernel data section range
pub fn kernel_data() -> (PhysAddr, PhysAddr) {
    (PhysAddr(sdata as usize), PhysAddr(edata as usize))
}

/// Get kernel bss section range
pub fn kernel_bss() -> (PhysAddr, PhysAddr) {
    (PhysAddr(sbss as usize), PhysAddr(ebss as usize))
}

/// Get kernel end address
pub fn kernel_end() -> PhysAddr {
    PhysAddr(ekernel as usize)
}

/// Get available physical memory range (after kernel)
pub fn available_memory() -> (PhysAddr, PhysAddr) {
    let start = kernel_end().page_align_up();
    let end = PhysAddr(MEMORY_END);
    (start, end)
}

/// Print memory layout
pub fn print_memory_layout() {
    log::info!("Memory Layout:");
    log::info!("  .text:   {:#x} - {:#x}", stext as usize, etext as usize);
    log::info!("  .rodata: {:#x} - {:#x}", srodata as usize, erodata as usize);
    log::info!("  .data:   {:#x} - {:#x}", sdata as usize, edata as usize);
    log::info!("  .bss:    {:#x} - {:#x}", sbss as usize, ebss as usize);
    log::info!("  kernel end: {:#x}", ekernel as usize);
    
    let (avail_start, avail_end) = available_memory();
    let size_mb = (avail_end.0 - avail_start.0) / 1024 / 1024;
    log::info!("  Available: {:#x} - {:#x} ({} MB)", 
               avail_start.0, avail_end.0, size_mb);
}

// ============================================================================
// Virtual Memory Layout (Sv39)
// ============================================================================

/// User space ends at 256 GB
pub const USER_SPACE_END: usize = 0x0000_0040_0000_0000;

/// User stack top
pub const USER_STACK_TOP: usize = 0x0000_0040_0000_0000;

/// User stack size (8 MB)
pub const USER_STACK_SIZE: usize = 8 * 1024 * 1024;

/// User heap starts after program segments
pub const USER_HEAP_INITIAL_SIZE: usize = 4 * 1024 * 1024; // 4 MB

/// Kernel space starts at high addresses (Sv39 high half)
pub const KERNEL_SPACE_START: usize = 0xFFFF_FFC0_0000_0000;

/// Physical to virtual offset for kernel direct mapping
/// We use identity mapping (PA == VA), so offset is 0
pub const PHYS_VIRT_OFFSET: usize = 0;

/// Convert physical address to virtual (kernel direct mapping)
/// With identity mapping, VA == PA
pub fn phys_to_virt(pa: PhysAddr) -> VirtAddr {
    VirtAddr(pa.0)
}

/// Convert virtual address to physical (kernel direct mapping)
/// With identity mapping, VA == PA
pub fn virt_to_phys(va: VirtAddr) -> PhysAddr {
    PhysAddr(va.0)
}
