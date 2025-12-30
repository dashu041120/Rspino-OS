//! ELF Loader
//!
//! Parses and loads ELF executables into memory.

use alloc::vec::Vec;
use alloc::vec;
use xmas_elf::{ElfFile, program::{ProgramHeader, Type}};

use crate::mm::{PhysAddr, VirtAddr, PAGE_SIZE, alloc_frame};

/// ELF load result
pub struct ElfInfo {
    /// Entry point address
    pub entry: VirtAddr,
    /// User stack top
    pub user_stack_top: VirtAddr,
    /// Program break (end of data segment)
    pub brk: VirtAddr,
    /// Loaded segments
    pub segments: Vec<LoadedSegment>,
}

/// A loaded program segment
pub struct LoadedSegment {
    pub vaddr: VirtAddr,
    pub size: usize,
    pub flags: SegmentFlags,
    pub data: Vec<u8>,
}

/// Segment permission flags
#[derive(Debug, Clone, Copy)]
pub struct SegmentFlags {
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
}

/// Parse and prepare ELF for loading
pub fn parse_elf(data: &[u8]) -> Result<ElfInfo, &'static str> {
    let elf = ElfFile::new(data).map_err(|_| "Invalid ELF file")?;
    
    // Verify it's a RISC-V 64-bit executable
    let header = elf.header;
    if header.pt1.magic != [0x7f, b'E', b'L', b'F'] {
        return Err("Invalid ELF magic");
    }
    
    if header.pt1.class() != xmas_elf::header::Class::SixtyFour {
        return Err("Not a 64-bit ELF");
    }
    
    if header.pt2.machine().as_machine() != xmas_elf::header::Machine::RISC_V {
        return Err("Not a RISC-V ELF");
    }
    
    let entry = VirtAddr(header.pt2.entry_point() as usize);
    
    let mut segments = Vec::new();
    let mut max_addr = 0usize;
    
    // Process loadable segments
    for ph in elf.program_iter() {
        if ph.get_type() == Ok(Type::Load) {
            let vaddr = ph.virtual_addr() as usize;
            let memsz = ph.mem_size() as usize;
            let filesz = ph.file_size() as usize;
            let offset = ph.offset() as usize;
            let flags = ph.flags();
            
            // Read segment data
            let mut seg_data = vec![0u8; memsz];
            if filesz > 0 && offset + filesz <= data.len() {
                seg_data[..filesz].copy_from_slice(&data[offset..offset + filesz]);
            }
            
            segments.push(LoadedSegment {
                vaddr: VirtAddr(vaddr),
                size: memsz,
                flags: SegmentFlags {
                    readable: flags.is_read(),
                    writable: flags.is_write(),
                    executable: flags.is_execute(),
                },
                data: seg_data,
            });
            
            // Track highest address for brk
            let seg_end = vaddr + memsz;
            if seg_end > max_addr {
                max_addr = seg_end;
            }
        }
    }
    
    if segments.is_empty() {
        return Err("No loadable segments");
    }
    
    // Align brk to page boundary
    let brk = VirtAddr((max_addr + PAGE_SIZE - 1) & !(PAGE_SIZE - 1));
    
    // User stack at top of lower half (just below 256GB)
    let user_stack_top = VirtAddr(0x0000_003f_ffff_f000);
    
    Ok(ElfInfo {
        entry,
        user_stack_top,
        brk,
        segments,
    })
}

/// Validate ELF header quickly
pub fn is_valid_elf(data: &[u8]) -> bool {
    data.len() >= 4 && &data[0..4] == &[0x7f, b'E', b'L', b'F']
}
