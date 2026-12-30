/* Single-hart QEMU virt, machine mode. Interrupts remain disabled. */
.section .text.init,"ax",@progbits
.globl _start
_start:
    csrw mie, zero
    csrci mstatus, 8
    csrr t0, mhartid
    bnez t0, .Lpark
    .option push
    .option norelax
    la gp, __global_pointer$
    .option pop
    la sp, _stack_top
    la t0, trap_entry
    csrw mtvec, t0
    la t0, _data_load
    la t1, _data_start
    la t2, _data_end
1:  bgeu t1, t2, 2f
    lw t3, 0(t0)
    sw t3, 0(t1)
    addi t0, t0, 4
    addi t1, t1, 4
    j 1b
2:  la t1, _bss_start
    la t2, _bss_end
3:  bgeu t1, t2, 4f
    sw zero, 0(t1)
    addi t1, t1, 4
    j 3b
4:  call mini_board_main
.Lpark:
    wfi
    j .Lpark

/* The test profile accepts only a machine-mode ECALL. */
.balign 4
trap_entry:
    addi sp, sp, -16
#if __riscv_xlen == 64
    sd t0, 0(sp)
    sd t1, 8(sp)
#else
    sw t0, 0(sp)
    sw t1, 4(sp)
#endif
    csrr t0, mcause
    li t1, 11
    bne t0, t1, unexpected_trap
    la t0, trap_count
    lw t1, 0(t0)
    addi t1, t1, 1
    sw t1, 0(t0)
    csrr t0, mepc
    addi t0, t0, 4
    csrw mepc, t0
#if __riscv_xlen == 64
    ld t0, 0(sp)
    ld t1, 8(sp)
#else
    lw t0, 0(sp)
    lw t1, 4(sp)
#endif
    addi sp, sp, 16
    mret
.weak unexpected_trap
unexpected_trap:
    j .Lpark
