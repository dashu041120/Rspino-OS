//! Device Drivers
//!
//! Provides hardware device drivers for the kernel.

pub mod virtio_blk;
// pub mod pci; 

pub use virtio_blk::{read_block, write_block, BLOCK_SIZE};

/// Initialize all device drivers
pub fn init() {
    // Try MMIO (for VirtIO MMIO)
    if virtio_blk::init_mmio() {
        log::info!("Block device initialized via MMIO");
    } else {
        log::warn!("No block device found");
    }
}
