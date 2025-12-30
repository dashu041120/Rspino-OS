//! Physical frame allocator
//!
//! Manages physical memory frames for page allocation.

use alloc::vec::Vec;
use spin::Mutex;
use super::address::{PhysAddr, PAGE_SIZE};

/// Frame allocator using a simple stack-based approach
pub struct FrameAllocator {
    /// Stack of free frames
    free_frames: Vec<PhysAddr>,
    /// Start of physical memory region
    start: PhysAddr,
    /// End of physical memory region
    end: PhysAddr,
    /// Number of allocated frames
    allocated: usize,
}

impl FrameAllocator {
    /// Create a new frame allocator
    pub const fn new() -> Self {
        Self {
            free_frames: Vec::new(),
            start: PhysAddr(0),
            end: PhysAddr(0),
            allocated: 0,
        }
    }
    
    /// Initialize the frame allocator with a memory region
    pub fn init(&mut self, start: PhysAddr, end: PhysAddr) {
        self.start = start.page_align_up();
        self.end = end.page_align_down();
        
        // Add all frames to the free list in reverse order
        // This ensures that pop() returns frames in ascending order, which is helpful
        // for contiguous allocation (like DMA)
        let mut current = self.end.0;
        while current > self.start.0 {
            current -= PAGE_SIZE;
            self.free_frames.push(PhysAddr(current));
        }
        
        log::info!(
            "Frame allocator: {} frames ({} MB) from {:#x} to {:#x}",
            self.free_frames.len(),
            self.free_frames.len() * PAGE_SIZE / 1024 / 1024,
            self.start.0,
            self.end.0
        );
    }
    
    /// Allocate a physical frame
    pub fn alloc(&mut self) -> Option<PhysAddr> {
        self.free_frames.pop().map(|frame| {
            self.allocated += 1;
            frame
        })
    }
    
    /// Deallocate a physical frame
    pub fn dealloc(&mut self, frame: PhysAddr) {
        // Validate the frame is within our range
        assert!(frame >= self.start && frame < self.end, "Invalid frame address");
        assert!(frame.is_page_aligned(), "Frame not page aligned");
        
        self.free_frames.push(frame);
        self.allocated -= 1;
    }
    
    /// Get number of free frames
    pub fn free_count(&self) -> usize {
        self.free_frames.len()
    }
    
    /// Get number of allocated frames
    pub fn allocated_count(&self) -> usize {
        self.allocated
    }
}

/// Global frame allocator
static FRAME_ALLOCATOR: Mutex<FrameAllocator> = Mutex::new(FrameAllocator::new());

/// Initialize the global frame allocator
pub fn init(start: PhysAddr, end: PhysAddr) {
    FRAME_ALLOCATOR.lock().init(start, end);
}

/// Allocate a physical frame
pub fn alloc_frame() -> Option<PhysAddr> {
    FRAME_ALLOCATOR.lock().alloc()
}

/// Deallocate a physical frame
pub fn dealloc_frame(frame: PhysAddr) {
    FRAME_ALLOCATOR.lock().dealloc(frame);
}

/// Get frame allocator statistics
pub fn frame_stats() -> (usize, usize) {
    let allocator = FRAME_ALLOCATOR.lock();
    (allocator.allocated_count(), allocator.free_count() + allocator.allocated_count())
}
