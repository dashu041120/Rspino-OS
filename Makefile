# RspinoOS Build Configuration for oscomp Competition

# Target architecture
ARCH := riscv64

# Output files (oscomp required names)
KERNEL_ELF := kernel/target/riscv64gc-unknown-none-elf/release/rspinos
KERNEL_QEMU := kernel-qemu

# QEMU settings (oscomp competition)
QEMU := qemu-system-riscv64
QEMU_MACHINE := virt
QEMU_MEMORY := 128M
QEMU_CPUS := 2
SDCARD := sdcard.img
SDCARD_ARCHIVE := sdcard.img.xz

# Build mode
MODE := release
CARGO_FLAGS := --release

# QEMU flags for oscomp competition
QEMU_FLAGS := \
	-machine $(QEMU_MACHINE) \
	-kernel $(KERNEL_QEMU) \
	-m $(QEMU_MEMORY) \
	-nographic \
	-smp $(QEMU_CPUS) \
	-bios default

# Add SD card if exists
ifneq ($(wildcard $(SDCARD)),)
QEMU_FLAGS += -drive file=$(SDCARD),if=none,format=raw,id=x0 \
	-device virtio-blk-device,drive=x0,bus=virtio-mmio-bus.0
endif

.PHONY: all build clean run debug setup-cargo

# Default target for oscomp competition
all: $(KERNEL_QEMU)

# Build and copy to kernel-qemu
$(KERNEL_QEMU): build
	@echo "Creating kernel-qemu..."
	cp $(KERNEL_ELF) $(KERNEL_QEMU)
	@echo "Build complete: $(KERNEL_QEMU)"

# Setup cargo config (rename cargo_config to .cargo for offline builds)
setup-cargo:
	@if [ -d "kernel/cargo_config" ] && [ ! -d "kernel/.cargo" ]; then \
		echo "Setting up kernel/.cargo from kernel/cargo_config..."; \
		mv kernel/cargo_config kernel/.cargo; \
	fi

# Build the kernel
build: setup-cargo
	@echo "Building RspinoOS kernel..."
	cd kernel && cargo build $(CARGO_FLAGS)

# Clean build artifacts
clean:
	cd kernel && cargo clean
	rm -f $(KERNEL_QEMU)
	rm -f sbi-qemu
	rm -f $(SDCARD)

# Prepare the SD card image from the compressed archive when needed.
$(SDCARD): $(SDCARD_ARCHIVE)
	@echo "Extracting SD card image..."
	xz -dc $(SDCARD_ARCHIVE) > $(SDCARD)
	@echo "SD card image ready: $(SDCARD)"

# Run in QEMU (oscomp style)
run: all $(SDCARD)
	@echo "Starting QEMU (oscomp mode)..."
	$(QEMU) $(QEMU_FLAGS)

# Run with local settings (non-competition)
run-local: all
	@echo "Starting QEMU..."
	$(QEMU) -machine virt -m 128M -smp 1 -nographic -bios default -kernel $(KERNEL_QEMU)

# Run with GDB server
debug: all $(SDCARD)
	@echo "Starting QEMU with GDB server on port 1234..."
	$(QEMU) $(QEMU_FLAGS) -s -S

# Show kernel info
info: build
	@echo "Kernel ELF info:"
	rust-readobj -h $(KERNEL_ELF) 2>/dev/null || riscv64-unknown-elf-readelf -h $(KERNEL_ELF)

# Check code style
fmt:
	cd kernel && cargo fmt

# Run clippy
clippy:
	cd kernel && cargo clippy

# Create a test SD card image with FAT32
sdcard:
	@echo "Creating test SD card image..."
	dd if=/dev/zero of=$(SDCARD) bs=1M count=32
	mkfs.vfat -F 32 $(SDCARD)
	@echo "SD card image created: $(SDCARD)"

# Show help
help:
	@echo "RspinoOS Build System (oscomp competition)"
	@echo ""
	@echo "Targets:"
	@echo "  all     - Build and create kernel-qemu (default)"
	@echo "  build   - Build the kernel"
	@echo "  run     - Build and run in QEMU (oscomp mode)"
	@echo "  run-local - Run with simple settings"
	@echo "  debug   - Build and run with GDB server"
	@echo "  clean   - Clean build artifacts"
	@echo "  sdcard  - Create test SD card image"
	@echo "  fmt     - Format code"
	@echo "  clippy  - Run linter"
