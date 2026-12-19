/* Standalone arm64 Image. The host links no drivers or runtime. */
.text
.globl _start
_start:
    b       entry
    .word   0
    .quad   0x80000
    .quad   image_end - _start
    .quad   0xa
    .quad   0, 0, 0
    .ascii  "ARM\x64"
    .word   0

entry:
    msr     daifset, #15
    cbz     x0, reset
    tst     x0, #7
    b.ne    reset
    ldr     w1, [x0]
    rev     w1, w1
    mov     w2, #0xfeed
    movk    w2, #0xd00d, lsl #16
    cmp     w1, w2
    b.ne    reset
    ldr     w1, [x0, #4]
    rev     w1, w1
    cmp     w1, #40
    b.lo    reset
    cmp     w1, #512, lsl #12
    b.hi    reset

    mrs     x1, cntfrq_el0
    cbz     w1, reset
    .ifdef SDC2_GCC
    /* Read only the SDC2 AHB and APPS branches. No accesses to either card controller. */
    movz    x5, #(SDC2_GCC & 0xffff)
    movk    x5, #((SDC2_GCC >> 16) & 0xffff), lsl #16
    ldr     w6, [x5, #8]
    ldr     w7, [x5, #4]
    dsb     sy
    ldr     w8, [x5, #8]
    ldr     w9, [x5, #4]
    cmp     w6, w8
    b.ne    reset
    cmp     w7, w9
    b.ne    reset

    /* Accept only the two consistent pairs of CLK_OFF and CLK_ENABLE bits. */
    mov     w8, #0x80000001
    and     w6, w6, w8
    and     w7, w7, w8
    mov     w9, #0x80000000
    mov     w2, #3
    cmp     w6, w9
    b.eq    apps
    cmp     w6, #1
    b.ne    reset
    add     w2, w2, #6
apps:
    cmp     w7, w9
    b.eq    delay
    cmp     w7, #1
    b.ne    reset
    add     w2, w2, #12
delay:
    .else
    mov     w2, #WAIT_SECONDS
    .endif
    umull   x2, w1, w2
    isb
    mrs     x3, cntvct_el0
wait:
    isb
    mrs     x4, cntvct_el0
    sub     x4, x4, x3
    cmp     x4, x2
    b.lo    wait

reset:
    /* PSCI SYSTEM_RESET via SMC, as specified by the nitrogen device tree. */
    mov     w0, #9
    movk    w0, #0x8400, lsl #16
    mov     x1, xzr
    mov     x2, xzr
    mov     x3, xzr
    smc     #0
halt:
    wfe
    b       halt
    .balign 4096, 0
image_end:
