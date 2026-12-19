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
    mov     w2, #WAIT_SECONDS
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
