/*
 * RspinoOS Linker Script for RISC-V 64
 * Target: QEMU virt machine
 * 
 * Memory Layout:
 * 0x80000000 - 0x80200000: OpenSBI (2MB)
 * 0x80200000 - : Kernel
 */

OUTPUT_ARCH(riscv)
ENTRY(_start)

BASE_ADDRESS = 0x80200000;

SECTIONS
{
    . = BASE_ADDRESS;
    
    skernel = .;

    /* Text section - executable code */
    .text : {
        stext = .;
        *(.text.entry)    /* Entry point first */
        *(.text .text.*)
        etext = .;
    }

    /* Read-only data */
    .rodata : ALIGN(4K) {
        srodata = .;
        *(.rodata .rodata.*)
        *(.srodata .srodata.*)
        erodata = .;
    }

    /* Initialized data */
    .data : ALIGN(4K) {
        sdata = .;
        *(.data .data.*)
        *(.sdata .sdata.*)
        edata = .;
    }

    /* Uninitialized data (BSS) */
    .bss : ALIGN(4K) {
        sbss = .;
        *(.bss .bss.*)
        *(.sbss .sbss.*)
        ebss = .;
    }

    ekernel = .;

    /* Discard debug info to reduce size */
    /DISCARD/ : {
        *(.eh_frame)
        *(.note .note.*)
    }
}
