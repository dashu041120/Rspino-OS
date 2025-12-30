//! Sv39 Page Table Implementation
//!
//! RISC-V Sv39 uses 3-level page tables with 4KB pages.
//! Virtual address: 39 bits (512 GB address space)
//! Physical address: 56 bits

use super::address::{PhysAddr, VirtAddr, PAGE_SIZE, PAGE_SIZE_BITS};
use super::frame::{alloc_frame, dealloc_frame};
use bitflags::bitflags;
use core::fmt;

/// Number of page table entries per page
const PTE_COUNT: usize = 512;

bitflags! {
    /// Page table entry flags
    #[derive(Debug, Clone, Copy)]
    pub struct PTEFlags: u64 {
        /// Valid
        const V = 1 << 0;
        /// Readable
        const R = 1 << 1;
        /// Writable
        const W = 1 << 2;
        /// Executable
        const X = 1 << 3;
        /// User accessible
        const U = 1 << 4;
        /// Global
        const G = 1 << 5;
        /// Accessed
        const A = 1 << 6;
        /// Dirty
        const D = 1 << 7;
        
        /// Read + Write
        const RW = Self::R.bits() | Self::W.bits();
        /// Read + Execute
        const RX = Self::R.bits() | Self::X.bits();
        /// Read + Write + Execute
        const RWX = Self::R.bits() | Self::W.bits() | Self::X.bits();
    }
}

/// Page table entry
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct PageTableEntry(u64);

impl PageTableEntry {
    /// Create an empty (invalid) PTE
    pub const fn empty() -> Self {
        Self(0)
    }
    
    /// Create a PTE with physical page number and flags
    pub fn new(ppn: usize, flags: PTEFlags) -> Self {
        Self(((ppn as u64) << 10) | flags.bits())
    }
    
    /// Create a PTE pointing to a physical address
    pub fn from_pa(pa: PhysAddr, flags: PTEFlags) -> Self {
        Self::new(pa.page_number(), flags)
    }
    
    /// Get flags
    pub fn flags(&self) -> PTEFlags {
        PTEFlags::from_bits_truncate(self.0)
    }
    
    /// Check if valid
    pub fn is_valid(&self) -> bool {
        self.flags().contains(PTEFlags::V)
    }
    
    /// Check if this is a leaf PTE (has R, W, or X set)
    pub fn is_leaf(&self) -> bool {
        let flags = self.flags();
        flags.intersects(PTEFlags::R | PTEFlags::W | PTEFlags::X)
    }
    
    /// Get physical page number
    pub fn ppn(&self) -> usize {
        ((self.0 >> 10) & 0xFFF_FFFF_FFFF) as usize
    }
    
    /// Get physical address
    pub fn pa(&self) -> PhysAddr {
        PhysAddr(self.ppn() << PAGE_SIZE_BITS)
    }
    
    /// Set flags
    pub fn set_flags(&mut self, flags: PTEFlags) {
        self.0 = (self.0 & !0x3FF) | flags.bits();
    }
}

impl fmt::Debug for PageTableEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PTE({:#x}, {:?})", self.pa().0, self.flags())
    }
}

/// A single page table (4KB, 512 entries)
#[repr(C, align(4096))]
pub struct PageTable {
    entries: [PageTableEntry; PTE_COUNT],
}

impl PageTable {
    /// Create an empty page table
    pub const fn empty() -> Self {
        Self {
            entries: [PageTableEntry::empty(); PTE_COUNT],
        }
    }
    
    /// Get entry at index
    pub fn entry(&self, index: usize) -> &PageTableEntry {
        &self.entries[index]
    }
    
    /// Get mutable entry at index
    pub fn entry_mut(&mut self, index: usize) -> &mut PageTableEntry {
        &mut self.entries[index]
    }
    
    /// Iterate over all valid entries
    pub fn iter(&self) -> impl Iterator<Item = (usize, &PageTableEntry)> {
        self.entries.iter().enumerate().filter(|(_, e)| e.is_valid())
    }
}

/// Root page table structure with allocation support
pub struct RootPageTable {
    root: PhysAddr,
}

impl RootPageTable {
    /// Create a new empty root page table
    pub fn new() -> Option<Self> {
        let frame = alloc_frame()?;
        // Zero the page
        unsafe {
            core::ptr::write_bytes(frame.0 as *mut u8, 0, PAGE_SIZE);
        }
        Some(Self { root: frame })
    }
    
    /// Create from existing root page table address
    pub fn from_pa(root: PhysAddr) -> Self {
        Self { root }
    }
    
    /// Get root physical address
    pub fn root_pa(&self) -> PhysAddr {
        self.root
    }
    
    /// Get SATP value for this page table
    pub fn satp(&self) -> usize {
        // Mode 8 = Sv39
        (8 << 60) | (self.root.page_number())
    }
    
    /// Map a virtual address to a physical address
    pub fn map(&mut self, va: VirtAddr, pa: PhysAddr, flags: PTEFlags) -> Result<(), MapError> {
        let vpn = va.vpn();
        let mut ppn = self.root.page_number();
        
        // Walk levels 2, 1 (create intermediate tables as needed)
        for level in (1..3).rev() {
            let table = unsafe { &mut *((ppn << PAGE_SIZE_BITS) as *mut PageTable) };
            let pte = table.entry_mut(vpn[level]);
            
            if !pte.is_valid() {
                // Allocate new page table
                let new_frame = alloc_frame().ok_or(MapError::OutOfMemory)?;
                unsafe {
                    core::ptr::write_bytes(new_frame.0 as *mut u8, 0, PAGE_SIZE);
                }
                *pte = PageTableEntry::new(new_frame.page_number(), PTEFlags::V);
            } else if pte.is_leaf() {
                // Already a leaf at intermediate level (huge page)
                return Err(MapError::AlreadyMapped);
            }
            
            ppn = pte.ppn();
        }
        
        // Set the leaf entry (level 0)
        let table = unsafe { &mut *((ppn << PAGE_SIZE_BITS) as *mut PageTable) };
        let pte = table.entry_mut(vpn[0]);
        
        if pte.is_valid() {
            return Err(MapError::AlreadyMapped);
        }
        
        *pte = PageTableEntry::from_pa(pa, flags | PTEFlags::V | PTEFlags::A | PTEFlags::D);
        Ok(())
    }
    
    /// Unmap a virtual address
    pub fn unmap(&mut self, va: VirtAddr) -> Result<PhysAddr, UnmapError> {
        let vpn = va.vpn();
        let mut ppn = self.root.page_number();
        
        // Walk to level 0
        for level in (1..3).rev() {
            let table = unsafe { &mut *((ppn << PAGE_SIZE_BITS) as *mut PageTable) };
            let pte = table.entry(vpn[level]);
            
            if !pte.is_valid() {
                return Err(UnmapError::NotMapped);
            }
            if pte.is_leaf() {
                // Huge page - not supported for now
                return Err(UnmapError::NotMapped);
            }
            
            ppn = pte.ppn();
        }
        
        let table = unsafe { &mut *((ppn << PAGE_SIZE_BITS) as *mut PageTable) };
        let pte = table.entry_mut(vpn[0]);
        
        if !pte.is_valid() {
            return Err(UnmapError::NotMapped);
        }
        
        let pa = pte.pa();
        *pte = PageTableEntry::empty();
        
        Ok(pa)
    }
    
    /// Translate virtual address to physical address
    pub fn translate(&self, va: VirtAddr) -> Option<PhysAddr> {
        let vpn = va.vpn();
        let mut ppn = self.root.page_number();
        
        for level in (0..3).rev() {
            let table = unsafe { &*((ppn << PAGE_SIZE_BITS) as *const PageTable) };
            let pte = table.entry(vpn[level]);
            
            if !pte.is_valid() {
                return None;
            }
            
            if pte.is_leaf() {
                // Found leaf - calculate physical address
                let offset_bits = PAGE_SIZE_BITS + level * 9;
                let offset_mask = (1 << offset_bits) - 1;
                let pa = (pte.ppn() << PAGE_SIZE_BITS) | (va.0 & offset_mask);
                return Some(PhysAddr(pa));
            }
            
            ppn = pte.ppn();
        }
        
        None
    }
    /// Clone the page table for fork
    /// Deep copies user pages (U bit set), shares kernel pages (U bit clear)
    pub fn clone_from(&self) -> Option<Self> {
        let mut new_table = Self::new()?;
        
        // Iterate over all valid entries in the source table
        // We do a manual walk since we need to clone the structure
        unsafe {
            self.clone_recursive(2, self.root, new_table.root)?;
        }
        
        Some(new_table)
    }

    /// Recursive clone helper
    /// level: current level (3=Root, 2=GiB, 1=MiB, 0=4KB) -> Wait, Sv39 has 3 levels: 2, 1, 0. Root is at level 2.
    /// code uses loop 2..0 in map.
    unsafe fn clone_recursive(&self, level: usize, src_pa: PhysAddr, dst_pa: PhysAddr) -> Option<()> {
        let src_table = &*((src_pa.0) as *const PageTable);
        let dst_table = &mut *((dst_pa.0) as *mut PageTable);
        
        for (i, src_pte) in src_table.entries.iter().enumerate() {
            if !src_pte.is_valid() {
                continue;
            }
            
            let dst_pte = &mut dst_table.entries[i];
            
            if src_pte.is_leaf() {
                // Leaf node
                let flags = src_pte.flags();
                let src_frame = src_pte.pa();
                
                if flags.contains(PTEFlags::U) {
                    // User page: Deep copy
                    let dst_frame = alloc_frame()?;
                    
                    // Copy data
                    core::ptr::copy_nonoverlapping(
                        src_frame.0 as *const u8,
                        dst_frame.0 as *mut u8,
                        PAGE_SIZE
                    );
                    
                    *dst_pte = PageTableEntry::from_pa(dst_frame, flags);
                } else {
                    // Kernel page: Share mapping (identity or shared kernel space)
                    *dst_pte = *src_pte;
                }
            } else {
                // Intermediate node
                // Allocate new table for child
                let new_table_frame = alloc_frame()?;
                // Zero it
                core::ptr::write_bytes(new_table_frame.0 as *mut u8, 0, PAGE_SIZE);
                
                *dst_pte = PageTableEntry::new(new_table_frame.page_number(), PTEFlags::V);
                
                // Recurse (next level is level - 1)
                if level > 0 {
                   self.clone_recursive(level - 1, src_pte.pa(), new_table_frame)?;
                }
            }
        }
        
        Some(())
    }

    /// Recursively free page table frames
    unsafe fn free_recursive(&self, level: usize, pa: PhysAddr) {
        let table = &mut *((pa.0) as *mut PageTable);
        for i in 0..PTE_COUNT {
            let entry = table.entry(i);
            if entry.is_valid() {
                let child_pa = entry.pa();
                if entry.is_leaf() {
                    // Only free user pages
                    if entry.flags().contains(PTEFlags::U) {
                        dealloc_frame(child_pa);
                    }
                } else {
                    // Free child table
                    if level > 0 {
                        self.free_recursive(level - 1, child_pa);
                        dealloc_frame(child_pa);
                    }
                }
            }
        }
    }
}

impl Drop for RootPageTable {
    fn drop(&mut self) {
        unsafe {
            self.free_recursive(2, self.root);
        }
        dealloc_frame(self.root);
    }
}

/// Map error type
#[derive(Debug)]
pub enum MapError {
    OutOfMemory,
    AlreadyMapped,
    InvalidAddress,
}

/// Unmap error type
#[derive(Debug)]
pub enum UnmapError {
    NotMapped,
}

/// Flush TLB for a specific address
#[inline(always)]
pub fn sfence_vma(va: VirtAddr) {
    unsafe {
        core::arch::asm!("sfence.vma {}, x0", in(reg) va.0);
    }
}

/// Flush entire TLB
#[inline(always)]
pub fn sfence_vma_all() {
    unsafe {
        core::arch::asm!("sfence.vma");
    }
}
