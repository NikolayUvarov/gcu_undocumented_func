.section .entry,"ax"
.globl _start
_start:
    b       enter
    .word   0
    .quad   0x80000
    .quad   image_end - _start
    .quad   0xa
    .quad   0, 0, 0
    .ascii  "ARM\x64"
    .word   0
enter:
    msr     daifset, #15
    adr     x4, vectors
    mrs     x3, CurrentEL
    cmp     x3, #4
    b.eq    1f
    cmp     x3, #8
    b.ne    reset
    msr     vbar_el2, x4
    b       2f
1:  msr     vbar_el1, x4
2:  isb
    cbz     x0, reset
    tst     x0, #7
    b.ne    reset
    adr     x1, _start
    adr     x2, image_end
    tst     x1, #4095
    b.ne    reset
    ldr     w5, [x0, #4]
    rev     w5, w5
    cmp     w5, #40
    b.lo    reset
    cmp     w5, #512, lsl #12
    b.hi    reset
    adds    x6, x0, x5
    b.cs    reset
    cmp     x6, x1
    b.ls    3f
    cmp     x0, x2
    b.lo    reset
3:  adr     x4, stack_top
    mov     sp, x4
    mov     x4, x3
    mov     x3, x5
    adr     x5, scratch_start
    adr     x6, stack_top
    bl      inspect
    mrs     x1, cntfrq_el0
    cbz     w1, reset
    umull   x2, w1, w0
    isb
    mrs     x3, cntvct_el0
4:  isb
    mrs     x4, cntvct_el0
    sub     x4, x4, x3
    cmp     x4, x2
    b.lo    4b
.globl reset
reset:
    mov     w0, #9
    movk    w0, #0x8400, lsl #16
    mov     x1, xzr
    mov     x2, xzr
    mov     x3, xzr
    smc     #0
5:  wfe
    b       5b
.balign 2048, 0
vectors:
.rept 16
    b reset
    .space 124
.endr
