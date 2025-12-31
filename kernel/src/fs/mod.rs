//! File System
//!
//! Provides VFS abstraction, file descriptor management, and file operations.

pub mod fd;
pub mod vfs;
pub mod stdio;
pub mod fat32;
// pub mod ext4;

pub use fd::{FileDescriptor, FdTable};
pub use vfs::{File, FileType, FileStat, OpenFlags};
pub use fat32::{list_root_files, read_file};
// pub use ext4::{list_bin_files, read_file, file_exists, init as init_ext4};

/// Initialize file system
pub fn init() {
    log::info!("File system initialized");
}

/// Initialize FAT32 from SD card (legacy)
pub fn init_fat32() -> bool {
    fat32::init()
}
