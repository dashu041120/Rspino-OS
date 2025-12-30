//! VirtIO Block Device Driver
//!
//! Provides block device access through VirtIO for QEMU virt platform.

use alloc::vec::Vec;
use core::ptr::NonNull;
use spin::Mutex;
use virtio_drivers::{
    device::blk::VirtIOBlk, 
    transport::{mmio::{MmioTransport, VirtIOHeader}, Transport}, 
    Hal
};

use crate::mm::{PhysAddr, PAGE_SIZE, alloc_frame, dealloc_frame};

/// VirtIO MMIO base address on QEMU virt platform
const VIRTIO_MMIO_BASE: usize = crate::mm::config::VIRTIO_MMIO_BASE;
/// VirtIO MMIO size per device
const VIRTIO_MMIO_SIZE: usize = crate::mm::config::VIRTIO_MMIO_SIZE;

/// Global block device (MMIO only)
pub static BLOCK_DEVICE: Mutex<Option<VirtIOBlk<HalImpl, MmioTransport>>> = Mutex::new(None);

/// HAL implementation for virtio-drivers
pub struct HalImpl;

unsafe impl Hal for HalImpl {
    fn dma_alloc(pages: usize, _direction: virtio_drivers::BufferDirection) -> (virtio_drivers::PhysAddr, NonNull<u8>) {
        if pages == 0 {
            return (0, NonNull::dangling());
        }

        let mut frames: Vec<PhysAddr> = Vec::new();
        for i in 0..pages {
            if let Some(frame) = alloc_frame() {
                // Ensure contiguity
                if i > 0 {
                    let expected = frames[0].0 + i * PAGE_SIZE;
                    assert_eq!(frame.0, expected, "DMA allocation non-contiguous! Check allocator.");
                }
                frames.push(frame);
            } else {
                for f in frames {
                    dealloc_frame(f);
                }
                panic!("DMA allocation failed");
            }
        }
        
        // Use first frame address as base
        let paddr = frames[0].0;
        let vaddr = paddr; // Identity mapping
        
        // We leak the frames since they're managed by VirtIO
        core::mem::forget(frames);
        
        (paddr, NonNull::new(vaddr as *mut u8).unwrap())
    }

    unsafe fn dma_dealloc(paddr: virtio_drivers::PhysAddr, _vaddr: NonNull<u8>, pages: usize) -> i32 {
        for i in 0..pages {
            dealloc_frame(PhysAddr(paddr + i * PAGE_SIZE));
        }
        0
    }

    unsafe fn mmio_phys_to_virt(paddr: virtio_drivers::PhysAddr, _size: usize) -> NonNull<u8> {
        // Identity mapping
        NonNull::new(paddr as *mut u8).unwrap()
    }

    unsafe fn share(buffer: NonNull<[u8]>, _direction: virtio_drivers::BufferDirection) -> virtio_drivers::PhysAddr {
        // Identity mapping - physical = virtual
        buffer.as_ptr() as *const u8 as usize
    }

    unsafe fn unshare(_paddr: virtio_drivers::PhysAddr, _buffer: NonNull<[u8]>, _direction: virtio_drivers::BufferDirection) {
        // Nothing to do with identity mapping
    }
}

/// Initialize VirtIO block device (MMIO Probe)
pub fn init_mmio() -> bool {
    log::info!("Scanning for MMIO VirtIO devices...");
    
    // Scan VirtIO MMIO regions
    for i in 0..8 {
        let addr = VIRTIO_MMIO_BASE + i * VIRTIO_MMIO_SIZE;
        
        if let Some(blk) = probe_virtio_blk_mmio(addr) {
            log::info!("Found VirtIO block device (MMIO) at {:#x}, capacity: {} sectors", 
                      addr, blk.capacity());
            *BLOCK_DEVICE.lock() = Some(blk);
            return true;
        }
    }
    
    false
}

/// Probe for MMIO VirtIO block device
fn probe_virtio_blk_mmio(addr: usize) -> Option<VirtIOBlk<HalImpl, MmioTransport>> {
    let header = NonNull::new(addr as *mut VirtIOHeader)?;
    
    let transport = unsafe { MmioTransport::new(header) }.ok()?;
    
    if transport.device_type() != virtio_drivers::transport::DeviceType::Block {
        return None;
    }
    
    VirtIOBlk::new(transport).ok()
}

/// Read sectors from block device
pub fn read_block(sector: usize, buf: &mut [u8]) -> Result<(), &'static str> {
    let mut device = BLOCK_DEVICE.lock();
    let blk = device.as_mut().ok_or("Block device not initialized")?;
    
    let mut current_sector = sector;
    for chunk in buf.chunks_mut(BLOCK_SIZE) {
        blk.read_blocks(current_sector, chunk).map_err(|_| "Read failed")?;
        current_sector += 1;
    }
    Ok(())
}

/// Write sectors to block device  
pub fn write_block(sector: usize, buf: &[u8]) -> Result<(), &'static str> {
    let mut device = BLOCK_DEVICE.lock();
    let blk = device.as_mut().ok_or("Block device not initialized")?;
    
    let mut current_sector = sector;
    for chunk in buf.chunks(BLOCK_SIZE) {
         blk.write_blocks(current_sector, chunk).map_err(|_| "Write failed")?;
         current_sector += 1;
    }
    Ok(())
}

/// Get device capacity in sectors
pub fn capacity() -> Option<u64> {
    BLOCK_DEVICE.lock().as_ref().map(|blk| blk.capacity())
}

/// Block size in bytes
pub const BLOCK_SIZE: usize = 512;
