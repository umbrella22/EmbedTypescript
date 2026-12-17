.section .text.start,"ax"
.globl _start
_start:
#ifdef __riscv_flen
    li t0, (1 << 13) /* FS=Initial: allow floating point in the Spike harness. */
    csrs mstatus, t0
#endif
    la t0, __bss_start
    la t1, __bss_end
1:  bgeu t0, t1, 2f
    sw zero, 0(t0)
    addi t0, t0, 4
    j 1b
2:  la t0, __stack_base
    la sp, __stack_top
    li t1, 0xa5a5a5a5
3:  sw t1, 0(t0)
    addi t0, t0, 4
    bltu t0, sp, 3b
    tail firmware
