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

/// Directory entry info for getdents
pub struct DirEntryInfo {
    pub name: String,
    pub inode: u64,
    pub file_type: u8,
}

/// List directory entries with full info
pub fn list_dir_entries(path: &str) -> Vec<DirEntryInfo> {
    let mut entries = Vec::new();
    
    let mut fs_guard = FS.lock();
    if let Some(ref mut fs) = *fs_guard {
        let root = fs.root_dir();
        
        // For root or current dir
        let path = path.trim_start_matches('/').trim_start_matches("./");
        
        if path.is_empty() || path == "." {
            // List root directory
            let mut inode = 2u64; // Start from 2, 1 is reserved
            for entry in root.iter() {
                if let Ok(entry) = entry {
                    let name = entry.file_name();
                    let file_type = if entry.is_dir() { 4 } else { 8 }; // DT_DIR=4, DT_REG=8
                    entries.push(DirEntryInfo {
                        name,
                        inode,
                        file_type,
                    });
                    inode += 1;
                }
            }
        } else {
            // Try to open as directory
            if let Ok(dir) = root.open_dir(path) {
                let mut inode = 100u64;
                for entry in dir.iter() {
                    if let Ok(entry) = entry {
                        let name = entry.file_name();
                        let file_type = if entry.is_dir() { 4 } else { 8 };
                        entries.push(DirEntryInfo {
                            name,
                            inode,
                            file_type,
                        });
                        inode += 1;
                    }
                }
            }
        }
    }
    
    entries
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

// ============================================================================
// VFS Implementation
// ============================================================================

use crate::fs::vfs::{File, FileStat, FileType, OpenFlags};
use crate::syscall::SysError;

/// File wrapper for FAT32
pub struct FAT32File {
    path: String,
    offset: Mutex<u64>,
    flags: OpenFlags,
}

impl FAT32File {
    pub fn new(path: String, flags: OpenFlags) -> Self {
        Self {
            path,
            offset: Mutex::new(0),
            flags,
        }
    }
}

impl File for FAT32File {
    fn read(&self, buf: &mut [u8]) -> Result<usize, SysError> {
        let mut fs_guard = FS.lock();
        let fs = fs_guard.as_mut().ok_or(SysError::EIO)?;
        let root = fs.root_dir();
        
        let mut file = match root.open_file(&self.path) {
            Ok(f) => f,
            Err(_) => return Err(SysError::ENOENT),
        };
        
        let mut offset = self.offset.lock();
        if file.seek(SeekFrom::Start(*offset)).is_err() {
            return Err(SysError::EIO);
        }
        
        match file.read(buf) {
            Ok(len) => {
                *offset += len as u64;
                Ok(len)
            }
            Err(_) => Err(SysError::EIO),
        }
    }
    
    fn write(&self, buf: &[u8]) -> Result<usize, SysError> {
        let mut fs_guard = FS.lock();
        let fs = fs_guard.as_mut().ok_or(SysError::EIO)?;
        let root = fs.root_dir();
        
        let mut file = match root.open_file(&self.path) {
            Ok(f) => f,
            Err(_) => return Err(SysError::ENOENT),
        };
        
        let mut offset = self.offset.lock();
        if self.flags.contains(OpenFlags::O_APPEND) {
            match file.seek(SeekFrom::End(0)) {
                Ok(pos) => *offset = pos,
                Err(_) => return Err(SysError::EIO),
            }
        } else {
            if file.seek(SeekFrom::Start(*offset)).is_err() {
                return Err(SysError::EIO);
            }
        }
        
        match file.write(buf) {
            Ok(len) => {
                *offset += len as u64;
                Ok(len)
            }
            Err(_) => Err(SysError::EIO),
        }
    }
    
    fn stat(&self) -> Result<FileStat, SysError> {
        let mut fs_guard = FS.lock();
        let fs = fs_guard.as_mut().ok_or(SysError::EIO)?;
        let root = fs.root_dir();
        
        let mut file = match root.open_file(&self.path) {
            Ok(f) => f,
            Err(_) => return Err(SysError::ENOENT),
        };
        
        let size = match file.seek(SeekFrom::End(0)) {
            Ok(pos) => pos,
            Err(_) => return Err(SysError::EIO),
        };
        
        Ok(FileStat::new(FileType::Regular, size as usize, 0))
    }
    
    fn readable(&self) -> bool { self.flags.readable() }
    fn writable(&self) -> bool { self.flags.writable() }
    
    fn seek(&self, offset: i64, whence: i32) -> Result<usize, SysError> {
        const SEEK_SET: i32 = 0;
        const SEEK_CUR: i32 = 1;
        const SEEK_END: i32 = 2;
        
        let mut off = self.offset.lock();
        
        let new_offset = match whence {
            SEEK_SET => {
                if offset < 0 {
                    return Err(SysError::EINVAL);
                }
                offset as u64
            }
            SEEK_CUR => {
                (*off as i64 + offset) as u64
            }
            SEEK_END => {
                // Need file size
                let mut fs_guard = FS.lock();
                let fs = fs_guard.as_mut().ok_or(SysError::EIO)?;
                let root = fs.root_dir();
                
                let mut file = root.open_file(&self.path).map_err(|_| SysError::ENOENT)?;
                let size = file.seek(SeekFrom::End(0)).map_err(|_| SysError::EIO)?;
                
                (size as i64 + offset) as u64
            }
            _ => return Err(SysError::EINVAL),
        };
        
        *off = new_offset;
        Ok(new_offset as usize)
    }
}

/// Directory wrapper for FAT32
pub struct FAT32Dir {
    path: String,
    flags: OpenFlags,
}

impl FAT32Dir {
    pub fn new(path: String, flags: OpenFlags) -> Self {
        Self { path, flags }
    }
}

impl File for FAT32Dir {
    fn read(&self, _buf: &mut [u8]) -> Result<usize, SysError> {
        Err(SysError::EISDIR)
    }
    fn write(&self, _buf: &[u8]) -> Result<usize, SysError> {
        Err(SysError::EISDIR)
    }
    fn stat(&self) -> Result<FileStat, SysError> {
        Ok(FileStat::new(FileType::Directory, 0, 0))
    }
    fn readable(&self) -> bool { true }
    fn writable(&self) -> bool { true }
}

/// Open a file in FAT32
pub fn open_file(path: &str, flags: OpenFlags) -> Result<Arc<dyn File>, SysError> {
    // Acquire lock to check/create
    {
        let mut fs_guard = FS.lock();
        let fs = fs_guard.as_mut().ok_or(SysError::ENODEV)?;
        let root = fs.root_dir();
        
        // Remove leading / and ./
        let mut name = path.trim();
        while name.starts_with('/') {
            name = &name[1..];
        }
        if name.starts_with("./") {
            name = &name[2..];
        }
        
        if name == "." || name == "" {
            return Ok(Arc::new(FAT32Dir::new(String::from(name), flags)));
        }
        
        // Try open as File
        if root.open_file(name).is_ok() {
            return Ok(Arc::new(FAT32File::new(String::from(name), flags)));
        }
        
        // Try open as Dir
        if root.open_dir(name).is_ok() {
            return Ok(Arc::new(FAT32Dir::new(String::from(name), flags)));
        }

        if flags.contains(OpenFlags::O_CREAT) {
            if root.create_file(name).is_err() {
                log::error!("fat32::open_file: create failed!");
                return Err(SysError::EIO);
            }
            return Ok(Arc::new(FAT32File::new(String::from(name), flags)));
        } else {
            return Err(SysError::ENOENT);
        }
    }
}

/// Create a directory
pub fn create_dir(path: &str) -> Result<(), SysError> {
    let mut fs_guard = FS.lock();
    let fs = fs_guard.as_mut().ok_or(SysError::ENODEV)?;
    let root = fs.root_dir();
    
    let mut name = path.trim();
    while name.starts_with('/') {
        name = &name[1..];
    }
    if name.starts_with("./") {
        name = &name[2..];
    }
    
    // Use map/map_err to drop Dir immediately
    root.create_dir(name)
        .map(|_| ())
        .map_err(|_| SysError::EEXIST)
}

/// Remove a file or directory
pub fn remove_file(path: &str) -> Result<(), SysError> {
    let mut fs_guard = FS.lock();
    let fs = fs_guard.as_mut().ok_or(SysError::ENODEV)?;
    let root = fs.root_dir();
    
    let mut name = path.trim();
    while name.starts_with('/') {
        name = &name[1..];
    }
    if name.starts_with("./") {
        name = &name[2..];
    }
    
    // fatfs uses remove for both? Or iterating entries?
    // Based on error message, try 'remove'
    if root.remove(name).is_ok() {
        return Ok(());
    }
    
    Err(SysError::ENOENT)
}
