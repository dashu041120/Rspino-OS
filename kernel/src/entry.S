/*
 * RspinoOS Entry Point for RISC-V 64
 * 
 * This is the first code executed after OpenSBI jumps to the kernel.
 * It sets up the stack and calls the Rust entry point.
 */

    .section .text.entry
    .globl _start
_start:
    /* Disable interrupts */
    csrw sie, zero
    csrw sip, zero

    /* Set up the stack pointer for the boot hart */
    la sp, boot_stack_top

    /* Clear BSS section */
    la t0, sbss
    la t1, ebss
    bgeu t0, t1, clear_bss_done
clear_bss_loop:
    sd zero, (t0)
    addi t0, t0, 8
    bltu t0, t1, clear_bss_loop
clear_bss_done:

    /* Save hart id (a0) and device tree pointer (a1) */
    /* These are passed by OpenSBI */
    mv s0, a0
    mv s1, a1

    /* Call Rust main function */
    /* a0 = hart_id, a1 = dtb_addr */
    mv a0, s0
    mv a1, s1
    call rust_main

    /* Should never return, but if it does, loop forever */
spin_forever:
    wfi
    j spin_forever

/*
 * Boot stack - 64KB for the initial boot hart
 */
    .section .bss.stack
    .align 12
    .globl boot_stack
boot_stack:
    .space 4096 * 16    /* 64 KB */
    .globl boot_stack_top
boot_stack_top:
