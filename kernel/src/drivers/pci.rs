//! PCI Bus Driver
//!
//! Scans PCI bus for VirtIO devices and initializes them.

use spin::Mutex;
use virtio_drivers::{
    transport::pci::{bus::{DeviceFunction, PciRoot}, PciTransport},
    device::blk::VirtIOBlk,
};

use crate::drivers::virtio_blk::{HalImpl, BLOCK_DEVICE, BlockDeviceType};

/// PCI ECAM Base Address
const PCI_ECAM_BASE: usize = crate::mm::config::PCI_ECAM_BASE;

/// Global PCI Root
static PCI_ROOT: Mutex<Option<PciRoot>> = Mutex::new(None);

/// Initialize PCI bus and scan for devices
pub fn init() {
    log::info!("Initializing PCI bus...");
    
    // Create PCI Root helper from virtio-drivers
    // Check if we can map ECAM safely
    let mut root = unsafe { PciRoot::new(PCI_ECAM_BASE as *mut u8, virtio_drivers::transport::pci::bus::Cam::Ecam) };
    
    // Scan bus 0
    for dev in 0..32 {
        for func in 0..8 {
            let df = DeviceFunction::new(0, dev, func);
            
            if let Some(device_info) = root.config_read32(df, 0) {
                if device_info == 0xFFFF_FFFF {
                    continue; // Device not present
                }
                
                let vendor_id = (device_info & 0xFFFF) as u16;
                let device_id = (device_info >> 16) as u16;
                
                // VirtIO Vendor ID is 0x1af4
                if vendor_id == 0x1af4 {
                    log::info!("Found PCI VirtIO device at {:?}: ID {:#x}", df, device_id);
                    init_virtio_device(&mut root, df, device_id);
                }
            }
        }
    }
    
    *PCI_ROOT.lock() = Some(root);
}

/// Initialize a VirtIO device found on PCI bus
fn init_virtio_device(root: &mut PciRoot, df: DeviceFunction, device_id: u16) {
    match PciTransport::new(root, df) {
        Ok(transport) => {
            log::info!("Initialized PCI transport for device {:?}", df);
            
            // Check device type (modern or transitional IDs)
            match device_id {
                // Network: 0x1000/0x1041, Block: 0x1001/0x1042
                0x1001 | 0x1042 => {
                    log::info!("Initializing VirtIO Block device...");
                    match VirtIOBlk::<HalImpl, PciTransport>::new(transport) {
                        Ok(blk) => {
                            log::info!("VirtIO Block device initialized, capacity: {} sectors", blk.capacity());
                            *BLOCK_DEVICE.lock() = Some(BlockDeviceType::Pci(blk));
                        }
                        Err(e) => log::error!("Failed to init block device: {:?}", e),
                    }
                }
                _ => log::warn!("Unsupported VirtIO device ID {:#x}", device_id),
            }
        }
        Err(e) => log::error!("Failed to create PCI transport: {:?}", e),
    }
}
