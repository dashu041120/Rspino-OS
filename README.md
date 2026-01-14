# RspinoOS

A RISC-V 64-bit macro kernel for the [oscomp](https://os.educg.net/) operating system competition.

## Features

- **Target Platform**: RISC-V 64 (QEMU virt machine)
- **Syscall Support**: 30+ Linux-compatible system calls
- **Memory Management**: Sv39 paging, mmap/brk support
- **Process Management**: fork/exec/wait process lifecycle
- **File System**: FAT32 with VFS abstraction

## Building

### Prerequisites

- Rust nightly (nightly-2024-10-01 or later)
- QEMU with RISC-V support
- `rust-objcopy` from `llvm-tools-preview`

### Quick Start

```bash
# Build the kernel
make build

# Run in QEMU
make run

# Run with debug support
make debug
```

## Project Structure

```
rspinos/
├── kernel/
│   ├── src/
│   │   ├── main.rs      # Kernel entry point
│   │   ├── console.rs   # Console output
│   │   ├── logging.rs   # Logging system
│   │   ├── sbi.rs       # SBI interface
│   │   ├── hal/         # Hardware abstraction
│   │   ├── mm/          # Memory management
│   │   ├── task/        # Process management
│   │   ├── fs/          # File system
│   │   └── syscall/     # System calls
│   └── Cargo.toml
├── specs/               # Design documents
├── Makefile
└── README.md
```

## Design Documents

See the `specs/` directory for detailed design documents:

- [Overview](specs/00-overview.md) - Architecture overview
- [Syscalls](specs/01-syscalls.md) - System call specifications
- [Memory](specs/02-memory.md) - Memory management design
- [Process](specs/03-process.md) - Process management design
- [FileSystem](specs/04-filesystem.md) - File system design
- [HAL](specs/05-hal.md) - Hardware abstraction layer
- [Signal](specs/06-signal.md) - Signal handling
- [Errno](specs/07-errno.md) - Error codes

## License

This project is multi-licensed at your option under one of the following licenses:

- Apache License 2.0
- Mulan Permissive Software License v2 (Mulan PSL v2)
- Mulan Public License v2 (Mulan PubL v2)
- Mulan Public License v1 (Mulan PubL v1)

See `LICENSE` and the `LICENSES/` directory for the full license texts.
