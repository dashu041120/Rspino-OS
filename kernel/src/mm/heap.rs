//! Kernel Heap Allocator
//!
//! Uses buddy_system_allocator to manage dynamic memory.

use buddy_system_allocator::LockedHeap;
use crate::mm::config::USER_HEAP_INITIAL_SIZE as KERNEL_HEAP_SIZE; // Use user heap size constant or define new one

/// Heap size (8 MB)
const HEAP_SIZE: usize = 8 * 1024 * 1024;

/// Heap space (BSS)
static mut HEAP_SPACE: [u8; HEAP_SIZE] = [0; HEAP_SIZE];

/// Global allocator
#[global_allocator]
static HEAP_ALLOCATOR: LockedHeap<32> = LockedHeap::empty();

/// Initialize heap allocator
pub fn init_heap() {
    unsafe {
        HEAP_ALLOCATOR.lock().init(HEAP_SPACE.as_ptr() as usize, HEAP_SIZE);
    }
}
