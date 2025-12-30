//! Program Loader
//!
//! Loads and executes ELF programs from the filesystem.

pub mod elf;

pub use elf::{parse_elf, is_valid_elf, ElfInfo};
