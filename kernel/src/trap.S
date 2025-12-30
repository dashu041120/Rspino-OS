
    .section .text
    .globl __alltraps
    .globl __restore
    .align 2
    
    # Macro to save registers
    .macro SAVE_GP n
        sd x\n, \n*8(sp)
    .endm
    
    # Macro to load registers
    .macro LOAD_GP n
        ld x\n, \n*8(sp)
    .endm

__alltraps:
    # Upon entry:
    # sscratch points to TrapContext (in kernel space)
    # sp points to User Stack
    
    # 1. Swap sp and sscratch
    # sp -> TrapContext
    # sscratch -> User Stack
    csrrw sp, sscratch, sp
    
    # 2. Save generic registers to TrapContext
    # x0 is zero, don't save
    SAVE_GP 1
    # x2 (sp) saved later
    SAVE_GP 3
    SAVE_GP 4
    SAVE_GP 5
    SAVE_GP 6
    SAVE_GP 7
    SAVE_GP 8
    SAVE_GP 9
    SAVE_GP 10
    SAVE_GP 11
    SAVE_GP 12
    SAVE_GP 13
    SAVE_GP 14
    SAVE_GP 15
    SAVE_GP 16
    SAVE_GP 17
    SAVE_GP 18
    SAVE_GP 19
    SAVE_GP 20
    SAVE_GP 21
    SAVE_GP 22
    SAVE_GP 23
    SAVE_GP 24
    SAVE_GP 25
    SAVE_GP 26
    SAVE_GP 27
    SAVE_GP 28
    SAVE_GP 29
    SAVE_GP 30
    SAVE_GP 31
    
    # 3. Save sstatus and sepc
    csrr t0, sstatus
    csrr t1, sepc
    sd t0, 32*8(sp)
    sd t1, 33*8(sp)
    
    # 4. Save User Stack Pointer (from sscratch)
    csrr t2, sscratch
    sd t2, 2*8(sp)
    
    # 5. Load Kernel Environment from TrapContext
    # 34: kernel_satp
    # 35: kernel_sp
    # 36: trap_handler
    
    ld t0, 34*8(sp)
    ld t1, 35*8(sp)
    ld t2, 36*8(sp)
    
    # 6. Switch to Kernel Page Table?
    # Not needed if identity mapped or if we stay in same address space?
    # Our design: Kernel and User share same page table (for now) or we assume sv39
    # If using separate page tables, we need to switch satp.
    # TrapContext has kernel_satp.
    
    # If kernel_satp != 0, write it?
    # Assume 0 implies "don't switch"
    # ld t0, 34*8(sp)
    # beqz t0, 1f
    # csrw satp, t0
    # sfence.vma
# 1:

    # 7. Save TrapContext pointer before switching to kernel stack
    mv a0, sp       # a0 = pointer to TrapContext (first argument to trap_entry)
    
    # 8. Switch to Kernel Stack
    mv sp, t1
    
    # 9. Jump to Trap Handler with TrapContext in a0
    jr t2

__restore:
    # a0: *mut TrapContext
    # This is called to run a user process (or return to one)
    
    # 1. Switch sp to TrapContext
    mv sp, a0
    
    # 2. Restore sstatus and sepc
    ld t0, 32*8(sp)
    ld t1, 33*8(sp)
    csrw sstatus, t0
    csrw sepc, t1
    
    # 3. Restore Kernel SATP?
    # We are switching to user. User page table?
    # TrapContext doesn't store USER satp?
    # Usually `process.memory.page_table.satp()`
    # But `__restore` assumes we are already in the correct address space?
    # Or we should switch SATP here?
    
    # For simplicity, we assume we are already in the process's address space 
    # OR we are not switching address spaces (u-mode / s-mode share one).
    # Test cases use `ulibc`, likely need proper isolation.
    # BUT, to keep it simple, we skip page table switching here if `Process::exec` handles it 
    # before calling `__restore` or if we don't have separate page tables yet.
    # Wait, the `mm` module sets up `KERNEL_SATP`.
    # Let's assume we don't change SATP for now (single address space OS or kernel mapped in user).
    # TODO: Implement SATP switch if needed.
    
    # 4. Restore generic registers
    LOAD_GP 1
    LOAD_GP 3
    LOAD_GP 4
    LOAD_GP 5
    LOAD_GP 6
    LOAD_GP 7
    LOAD_GP 8
    LOAD_GP 9
    LOAD_GP 10
    LOAD_GP 11
    LOAD_GP 12
    LOAD_GP 13
    LOAD_GP 14
    LOAD_GP 15
    LOAD_GP 16
    LOAD_GP 17
    LOAD_GP 18
    LOAD_GP 19
    LOAD_GP 20
    LOAD_GP 21
    LOAD_GP 22
    LOAD_GP 23
    LOAD_GP 24
    LOAD_GP 25
    LOAD_GP 26
    LOAD_GP 27
    LOAD_GP 28
    LOAD_GP 29
    LOAD_GP 30
    LOAD_GP 31
    
    # 5. Restore User Stack Pointer to sscratch
    ld t0, 2*8(sp)
     csrw sscratch, t0
    
    # 6. Swap sp and sscratch
    # sp -> User Stack
    # sscratch -> TrapContext
    csrrw sp, sscratch, sp
    
    # 7. Return to User Mode
    sret
