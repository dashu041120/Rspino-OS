//! Address types and constants
//!
//! Provides PhysAddr and VirtAddr types for type-safe address handling.

/// Page size: 4 KB
pub const PAGE_SIZE: usize = 4096;

/// Page size bits: 12
pub const PAGE_SIZE_BITS: usize = 12;

/// Physical address wrapper
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct PhysAddr(pub usize);

impl PhysAddr {
    /// Create a new physical address
    pub const fn new(addr: usize) -> Self {
        Self(addr)
    }
    
    /// Get the page number (PPN)
    pub const fn page_number(&self) -> usize {
        self.0 >> PAGE_SIZE_BITS
    }
    
    /// Get the page offset
    pub const fn page_offset(&self) -> usize {
        self.0 & (PAGE_SIZE - 1)
    }
    
    /// Check if the address is page aligned
    pub const fn is_page_aligned(&self) -> bool {
        self.page_offset() == 0
    }
    
    /// Align up to page boundary
    pub const fn page_align_up(&self) -> Self {
        Self((self.0 + PAGE_SIZE - 1) & !(PAGE_SIZE - 1))
    }
    
    /// Align down to page boundary
    pub const fn page_align_down(&self) -> Self {
        Self(self.0 & !(PAGE_SIZE - 1))
    }
}

impl From<usize> for PhysAddr {
    fn from(addr: usize) -> Self {
        Self(addr)
    }
}

impl From<PhysAddr> for usize {
    fn from(addr: PhysAddr) -> usize {
        addr.0
    }
}

/// Virtual address wrapper
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct VirtAddr(pub usize);

impl VirtAddr {
    /// Create a new virtual address
    pub const fn new(addr: usize) -> Self {
        Self(addr)
    }
    
    /// Get the page number (VPN)
    pub const fn page_number(&self) -> usize {
        self.0 >> PAGE_SIZE_BITS
    }
    
    /// Get the page offset
    pub const fn page_offset(&self) -> usize {
        self.0 & (PAGE_SIZE - 1)
    }
    
    /// Check if the address is page aligned
    pub const fn is_page_aligned(&self) -> bool {
        self.page_offset() == 0
    }
    
    /// Align up to page boundary
    pub const fn page_align_up(&self) -> Self {
        Self((self.0 + PAGE_SIZE - 1) & !(PAGE_SIZE - 1))
    }
    
    /// Align down to page boundary
    pub const fn page_align_down(&self) -> Self {
        Self(self.0 & !(PAGE_SIZE - 1))
    }
    
    /// Get VPN components for Sv39 (3-level page table)
    /// Returns [VPN0, VPN1, VPN2]
    pub const fn vpn(&self) -> [usize; 3] {
        let vpn = self.page_number();
        [
            (vpn >> 0) & 0x1FF,   // VPN[0]
            (vpn >> 9) & 0x1FF,   // VPN[1]
            (vpn >> 18) & 0x1FF,  // VPN[2]
        ]
    }
}

impl From<usize> for VirtAddr {
    fn from(addr: usize) -> Self {
        Self(addr)
    }
}

impl From<VirtAddr> for usize {
    fn from(addr: VirtAddr) -> usize {
        addr.0
    }
}

impl core::ops::Add<usize> for VirtAddr {
    type Output = Self;
    fn add(self, rhs: usize) -> Self {
        Self(self.0 + rhs)
    }
}

impl core::ops::Sub<usize> for VirtAddr {
    type Output = Self;
    fn sub(self, rhs: usize) -> Self {
        Self(self.0 - rhs)
    }
}

impl core::ops::Sub<VirtAddr> for VirtAddr {
    type Output = usize;
    fn sub(self, rhs: VirtAddr) -> usize {
        self.0 - rhs.0
    }
}
