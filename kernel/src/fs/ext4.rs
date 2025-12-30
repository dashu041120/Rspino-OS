//! Ext4 Filesystem Support
//!
//! Wraps the lwext4_rust crate for reading Ext4 images.

use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::NonNull;
use spin::Mutex;
use lwext4_rust::{BlockDevice, Ext4Error, Ext4Result, InodeType, SystemHal};

use crate::drivers::virtio_blk::{self, BLOCK_SIZE};

/// System HAL for lwext4
pub struct KernelHal;

impl SystemHal for KernelHal {
    fn now() -> Option<core::time::Duration> {
        // Return 0 for now (or implement timer based)
        Some(core::time::Duration::from_secs(0))
    }
}

/// Disk wrapper
pub struct Ext4Disk;

impl BlockDevice for Ext4Disk {
    fn read_blocks(&mut self, block_id: u64, buf: &mut [u8]) -> Ext4Result<usize> {
        let start_sector = block_id as usize; // partition block start?
        // Assume block_id is sector index (512 bytes)
        // lwext4 usually configures block size.
        
        let sectors = (buf.len() + BLOCK_SIZE - 1) / BLOCK_SIZE;
        
        for i in 0..sectors {
            let offset = i * BLOCK_SIZE;
            let len = core::cmp::min(BLOCK_SIZE, buf.len() - offset);
            
            // Temporary buffer for sector
            // To avoid stack overflow if buf is large, strictly buffer 512
            let mut sector_buf = [0u8; 512];
            
            if virtio_blk::read_block(start_sector + i, &mut sector_buf).is_err() {
                return Err(Ext4Error::new(1, None)); // EPERM/EIO
            }
            
            buf[offset..offset + len].copy_from_slice(&sector_buf[..len]);
        }
        
        Ok(buf.len())
    }

    fn write_blocks(&mut self, block_id: u64, buf: &[u8]) -> Ext4Result<usize> {
        let start_sector = block_id as usize;
        let sectors = (buf.len() + BLOCK_SIZE - 1) / BLOCK_SIZE;
        
        for i in 0..sectors {
            let offset = i * BLOCK_SIZE;
            let len = core::cmp::min(BLOCK_SIZE, buf.len() - offset);
            
            let mut sector_buf = [0u8; 512];
            
            // Read-modify-write if partial
            if len < BLOCK_SIZE {
                let _ = virtio_blk::read_block(start_sector + i, &mut sector_buf); // Ignore read error on partial write?
            }
            
            sector_buf[..len].copy_from_slice(&buf[offset..offset + len]);
            
            if virtio_blk::write_block(start_sector + i, &sector_buf).is_err() {
                 return Err(Ext4Error::new(1, None));
            }
        }
        
        Ok(buf.len())
    }

    fn num_blocks(&self) -> Ext4Result<u64> {
        Ok(virtio_blk::capacity().unwrap_or(0))
    }
}

/// Ext4 Config
const EXT4_CONFIG: lwext4_rust::FsConfig = lwext4_rust::FsConfig {
    bcache_size: 8,
};

/// Safe wrapper for Ext4Filesystem
pub struct SafeExt4Fs(lwext4_rust::Ext4Filesystem<KernelHal, Ext4Disk>);

// SAFETY: We strictly serialise access via Mutex, and assume lwext4 context can be moved.
unsafe impl Send for SafeExt4Fs {}
unsafe impl Sync for SafeExt4Fs {}

// Root inode number is always 2 in Ext4
const EXT4_ROOT_INO: u32 = 2;

impl SafeExt4Fs {
    /// Resolve path to inode number
    pub fn resolve_path(&mut self, path: &str) -> Result<u32, ()> {
        let mut current_ino = EXT4_ROOT_INO;
        for component in path.split('/').filter(|component| !component.is_empty()) {
            match self.0.lookup(current_ino, component) {
                Ok(mut result) => {
                    current_ino = result.entry().ino();
                }
                Err(_) => return Err(()),
            }
        }
        Ok(current_ino)
    }
}

/// Global Ext4 Filesystem
static FS: Mutex<Option<SafeExt4Fs>> = Mutex::new(None);

/// Initialize Ext4
pub fn init() -> bool {
    log::info!("Initializing Ext4 filesystem...");
    
    let disk = Ext4Disk;
    match lwext4_rust::Ext4Filesystem::new(disk, EXT4_CONFIG) {
        Ok(fs) => {
            log::info!("Ext4 filesystem mounted successfully");
            *FS.lock() = Some(SafeExt4Fs(fs));
            true
        }
        Err(e) => {
            log::error!("Failed to mount Ext4: {:?}", e);
            false
        }
    }
}

/// List files in /bin
pub fn list_bin_files() -> Vec<String> {
    let mut files = Vec::new();
    let mut fs_guard = FS.lock();
    if let Some(ref mut wrapper) = *fs_guard {
        if let Ok(bin_ino) = wrapper.resolve_path("/bin") {
             // Start from offset 0
             match wrapper.0.read_dir(bin_ino, 0) {
                 Ok(mut reader) => {
                     while let Some(entry) = reader.current() {
                         let name = entry.name();
                         if name != b"." && name != b".." {
                             if let Ok(name_str) = core::str::from_utf8(name) {
                                  files.push(String::from(name_str));
                             }
                         }
                         if reader.step().is_err() {
                             break;
                         }
                     }
                 }
                 Err(_) => {}
             }
        }
    }
    files
}

/// Read file content
pub fn read_file(path: &str) -> Option<Vec<u8>> {
    let mut fs_guard = FS.lock();
    let wrapper = fs_guard.as_mut()?;
    let ino = wrapper.resolve_path(path).ok()?;
    
    // Get size
    let mut attr = lwext4_rust::FileAttr::default();
    if wrapper.0.get_attr(ino, &mut attr).is_err() {
        return None;
    }
    let size = attr.size as usize;
    
    let mut buf = alloc::vec![0u8; size];
    match wrapper.0.read_at(ino, &mut buf, 0) {
        Ok(read_len) => {
            buf.truncate(read_len);
            Some(buf)
        }
        Err(_) => None,
    }
}

/// Check if file exists
pub fn file_exists(path: &str) -> bool {
    let mut fs_guard = FS.lock();
    if let Some(ref mut wrapper) = *fs_guard {
        wrapper.resolve_path(path).is_ok()
    } else {
        false
    }
}
