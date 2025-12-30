//! FAT32 Filesystem Support
//!
//! Wraps the fatfs crate for SD card access.

use alloc::string::String;
use alloc::vec::Vec;
use alloc::vec;
use alloc::sync::Arc;
use spin::Mutex;
use fatfs::{FileSystem, FsOptions, Read, Seek, SeekFrom, Write};

use crate::drivers::virtio_blk::{self, BLOCK_SIZE};

/// Sector-based block device for fatfs with internal buffering
/// Similar to Starry-OS SeekableDisk implementation
pub struct SectorDevice {
    /// Current block id
    block_id: u64,
    /// Offset within current block
    offset: usize,
    /// Read buffer (one block)
    read_buffer: [u8; BLOCK_SIZE],
    /// Whether read buffer is valid for current block_id
    read_buffer_valid: bool,
}

impl SectorDevice {
    pub fn new() -> Self {
        Self { 
            block_id: 0,
            offset: 0,
            read_buffer: [0u8; BLOCK_SIZE],
            read_buffer_valid: false,
        }
    }
    
    /// Get current position in bytes
    fn position(&self) -> u64 {
        self.block_id * BLOCK_SIZE as u64 + self.offset as u64
    }
    
    /// Set position, invalidating buffer if block changes
    fn set_position(&mut self, pos: u64) {
        let new_block = pos / BLOCK_SIZE as u64;
        let new_offset = (pos % BLOCK_SIZE as u64) as usize;
        
        if new_block != self.block_id {
            self.read_buffer_valid = false;
        }
        
        self.block_id = new_block;
        self.offset = new_offset;
    }
    
    /// Ensure read buffer contains current block
    fn fill_read_buffer(&mut self) -> Result<(), ()> {
        if !self.read_buffer_valid {
            virtio_blk::read_block(self.block_id as usize, &mut self.read_buffer).map_err(|_| ())?;
            self.read_buffer_valid = true;
        }
        Ok(())
    }
    
    /// Read partial block (from current offset to end of block or buf.len())
    fn read_partial(&mut self, buf: &mut [u8]) -> Result<usize, ()> {
        self.fill_read_buffer()?;
        
        let available = BLOCK_SIZE - self.offset;
        let to_copy = buf.len().min(available);
        
        buf[..to_copy].copy_from_slice(&self.read_buffer[self.offset..self.offset + to_copy]);
        
        self.offset += to_copy;
        if self.offset >= BLOCK_SIZE {
            self.block_id += 1;
            self.offset = 0;
            self.read_buffer_valid = false;
        }
        
        Ok(to_copy)
    }
}

impl fatfs::IoBase for SectorDevice {
    type Error = ();
}

impl fatfs::Read for SectorDevice {
    fn read(&mut self, mut buf: &mut [u8]) -> Result<usize, Self::Error> {
        let mut total_read = 0;
        
        // Read any partial block at current position
        if self.offset != 0 && !buf.is_empty() {
            let len = buf.len().min(BLOCK_SIZE - self.offset);
            let n = self.read_partial(&mut buf[..len])?;
            buf = &mut buf[n..];
            total_read += n;
        }
        
        // Read full blocks directly
        while buf.len() >= BLOCK_SIZE {
            virtio_blk::read_block(self.block_id as usize, &mut buf[..BLOCK_SIZE]).map_err(|_| ())?;
            buf = &mut buf[BLOCK_SIZE..];
            total_read += BLOCK_SIZE;
            self.block_id += 1;
            self.read_buffer_valid = false;
        }
        
        // Read remaining partial block
        if !buf.is_empty() {
            let n = self.read_partial(buf)?;
            total_read += n;
        }
        
        Ok(total_read)
    }
}

impl fatfs::Write for SectorDevice {
    fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        // Simplified write - read-modify-write for each block
        let mut total_written = 0;
        let mut remaining = buf;
        
        while !remaining.is_empty() {
            let mut sector_buf = [0u8; BLOCK_SIZE];
            virtio_blk::read_block(self.block_id as usize, &mut sector_buf).map_err(|_| ())?;
            
            let available = BLOCK_SIZE - self.offset;
            let to_copy = remaining.len().min(available);
            
            sector_buf[self.offset..self.offset + to_copy].copy_from_slice(&remaining[..to_copy]);
            virtio_blk::write_block(self.block_id as usize, &sector_buf).map_err(|_| ())?;
            
            remaining = &remaining[to_copy..];
            total_written += to_copy;
            
            self.offset += to_copy;
            if self.offset >= BLOCK_SIZE {
                self.block_id += 1;
                self.offset = 0;
            }
        }
        
        Ok(total_written)
    }
    
    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

impl fatfs::Seek for SectorDevice {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64, Self::Error> {
        let new_pos = match pos {
            SeekFrom::Start(n) => n,
            SeekFrom::Current(n) => (self.position() as i64 + n) as u64,
            SeekFrom::End(_) => return Err(()), // Not supported without knowing disk size
        };
        self.set_position(new_pos);
        Ok(self.position())
    }
}

/// Global filesystem instance
static FS: Mutex<Option<FileSystem<SectorDevice>>> = Mutex::new(None);

/// Initialize FAT32 filesystem from SD card
pub fn init() -> bool {
    log::info!("Initializing FAT32 filesystem...");
    
    let device = SectorDevice::new();
    
    match FileSystem::new(device, FsOptions::new()) {
        Ok(fs) => {
            log::info!("FAT32 filesystem mounted successfully");
            *FS.lock() = Some(fs);
            true
        }
        Err(e) => {
            log::error!("Failed to mount FAT32 filesystem: {:?}", e);
            false
        }
    }
}

/// List files in root directory
pub fn list_root_files() -> Vec<String> {
    let mut files = Vec::new();
    
    let mut fs_guard = FS.lock();
    if let Some(ref mut fs) = *fs_guard {
        let root = fs.root_dir();
        for entry in root.iter() {
            if let Ok(entry) = entry {
                let name = entry.file_name();
                if !name.starts_with('.') {
                    files.push(name);
                }
            }
        }
    }
    
    files
}

/// Read file contents
pub fn read_file(name: &str) -> Option<Vec<u8>> {
    let mut fs_guard = FS.lock();
    let fs = fs_guard.as_mut()?;
    
    let root = fs.root_dir();
    let mut file = root.open_file(name).ok()?;
    
    // Get file size
    let size = file.seek(SeekFrom::End(0)).ok()? as usize;
    file.seek(SeekFrom::Start(0)).ok()?;
    
    // Read contents
    let mut buf = vec![0u8; size];
    let mut pos = 0;
    while pos < size {
        match file.read(&mut buf[pos..]) {
            Ok(0) => break,
            Ok(n) => pos += n,
            Err(_) => return None,
        }
    }
    
    Some(buf)
}

/// Check if file exists
pub fn file_exists(name: &str) -> bool {
    let mut fs_guard = FS.lock();
    if let Some(ref mut fs) = *fs_guard {
        let root = fs.root_dir();
        root.open_file(name).is_ok()
    } else {
        false
    }
}
