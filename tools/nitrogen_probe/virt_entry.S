// This raw Image accepts only QEMU virt at its fixed RAM base, booted directly at EL1.
.section .entry,"ax"
.global _start
_start:
    b 1f
    .word 0
    .quad 0x80000
    .quad image_end - _start
    .quad 0xa
    .quad 0,0,0
    .ascii "ARM\x64"
    .word 0
1:  msr daifset, #15
    mrs x3, CurrentEL
    cmp x3, #4
    b.ne stop
    adr x4, _start
    mov x3, #0x40080000
    cmp x4, x3
    b.ne stop
    mrs x3, sctlr_el1
    mov x5, #0x1005
    tst x3, x5
    b.ne stop
    adr x4, vectors
    msr vbar_el1, x4
    isb
    adrp x1, info
    mov sp, x1
    adrp x2, image_end
    adrp x3, l0
    adrp x4, l1
    orr x4, x4, #3
    str x4, [x3]
    dsb sy
    msr ttbr0_el1, x3
    mov x4, #0xff00
    movk x4, #0x44, lsl #16
    msr mair_el1, x4
    mrs x4, id_aa64mmfr0_el1
    and x4, x4, #15
    mov x5, #5
    cmp x4, x5
    csel x4, x4, x5, lo
    lsl x4, x4, #32
    mov x5, #0x3510
    movk x5, #0x80, lsl #16
    orr x4, x4, x5
    msr tcr_el1, x4
    isb
    tlbi vmalle1
    dsb sy
    isb
    mrs x4, sctlr_el1
    mov x5, #0x1005
    orr x4, x4, x5
    msr sctlr_el1, x4
    isb
    bl enter
stop:
    wfe
    b stop
.balign 2048, 0
vectors:
.rept 16
    b stop
    .space 124
.endr

.section .arena,"aw",%progbits
.balign 4096
l0: .space 4096
l1: .quad 0x0060000000000401
    .quad 0x0040000040000705
    .space 4080
    .space 262144
info:
    .space 8192
