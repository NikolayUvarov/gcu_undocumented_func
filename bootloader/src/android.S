// arm64 Image. The firmware places the complete payload at a page-aligned address.
.section .entry,"ax"
.globl _start
_start:
    b entry
    .word 0
    .quad 0x80000
    .quad image_end - _start
    .quad 0xa
    .quad 0, 0, 0
    .ascii "ARM\x64"
    .word 0
entry:
    msr daifset, #15
    mrs x3, CurrentEL
    cmp x3, #4
    b.ne halt
    adr x4, vectors
    msr vbar_el1, x4
    isb
    adr x1, _start
    tst x1, #4095
    b.ne reset
    mrs x4, sctlr_el1
    mov x5, #0x1005
    tst x4, x5
    b.ne reset
    cbz x0, reset
    tst x0, #7
    b.ne reset
    adrp x2, image_end
    // Relocate only in-Image references in the loader's constant tables before calling Rust.
    adr x7, relas
    adr x8, relas_end
    adr x9, ptrs
    adr x10, ptrs_end
1:  cmp x7, x8
    b.hs 2f
    ldp x11, x12, [x7], #16
    ldr x13, [x7], #8
    cmp x12, #1027
    b.ne reset
    tst x11, #7
    b.ne reset
    adds x11, x1, x11
    b.cs reset
    cmp x11, x9
    b.lo reset
    cmp x11, x10
    b.hs reset
    adds x13, x1, x13
    b.cs reset
    cmp x13, x2
    b.hi reset
    str x13, [x11]
    b 1b
2:  adrp x3, heap
    adrp x4, frames
    adrp x5, record
    adrp x6, copied_fdt
    mov sp, x5
    bl enter
.globl reset
reset:
    mov w0, #9
    movk w0, #0x8400, lsl #16
    mov x1, xzr
    mov x2, xzr
    mov x3, xzr
.if {virt}
    hvc #0
.else
    smc #0
.endif
halt:
    wfe
    b halt
.balign 2048, 0
vectors:
.rept 16
    b reset
    .space 124
.endr
