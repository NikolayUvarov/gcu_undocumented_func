/* SDCC2 only. CMD0 and CMD8 have no data phase. No power, DMA or transfer-mode writes. */
    mov     w21, #216
    mov     w13, #0x307
    tst     w24, w13
    b.ne    restore_internal
    ldrh    w13, [x25, #0x3e]
    tbnz    w13, #3, restore_internal
    ldrb    w13, [x25, #0x2f]
    cbnz    w13, restore_internal
    mov     w21, #222
    mov     w7, #1
    movk    w7, #15, lsl #16
    ldr     w24, [x25, #0x30]
    lsr     w13, w24, #15
    cbnz    w13, restore_internal
    tbnz    w24, #0, restore_internal
    ldr     w26, [x25, #0x34]
    ldr     w27, [x25, #0x38]
    ldr     w28, [x25, #8]
    cmn     w26, #1
    b.eq    restore_internal
    cmn     w27, #1
    b.eq    restore_internal
    mov     w21, #228
    str     wzr, [x25, #0x38]
    dsb     sy
    ldr     w13, [x25, #0x38]
    cbnz    w13, ident_masks
    orr     w6, w26, w7
    str     w6, [x25, #0x34]
    dsb     sy
    ldr     w13, [x25, #0x34]
    cmp     w13, w6
    b.ne    ident_masks

    /* One millisecond at the requested 400 kHz exceeds 74 clock periods. */
    .macro pause_ms
    mov     w16, #1000
    udiv    w6, w1, w16
    cbz     w6, ident_stop
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
1:  isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x6
    b.hs    2f
    subs    w16, w16, #1
    b.ne    1b
    b       ident_stop
2:
    .endm

    .macro ready_for_cmd
    ldrh    w13, [x25, #0x2c]
    cmp     w13, #7
    b.ne    ident_stop
    ldrb    w13, [x25, #0x29]
    cmp     w13, w4
    b.ne    ident_stop
    ldr     w13, [x25, #0x240]
    cmp     w13, w8
    b.ne    ident_stop
    ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.ne    ident_stop
    ldr     w13, [x25, #0x30]
    cmp     w13, w24
    b.ne    ident_stop
    .endm

    .macro issue arg, cmd, code
    mov     w21, #\code
    mov     w6, #\arg
    str     w6, [x25, #8]
    dsb     sy
    ldr     w13, [x25, #8]
    cmp     w13, w6
    b.ne    ident_stop
    mov     w6, #\cmd
    strh    w6, [x25, #0xe]
    dsb     sy
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
1:  ldr     w13, [x25, #0x30]
    lsr     w6, w13, #15
    cbnz    w6, 2f
    tbnz    w13, #0, 3f
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    ident_stop
    subs    w16, w16, #1
    b.ne    1b
    b       ident_stop
2:  add     w21, w21, #6
    tbnz    w13, #16, ident_stop
    add     w21, w21, #6
    b       ident_stop
3:  mov     w6, #1
    str     w6, [x25, #0x30]
    dsb     sy
    .endm

    mov     w21, #234
    mov     w6, #5
    strh    w6, [x25, #0x2c]
    dsb     sy
    pause_ms
    ready_for_cmd
    issue   0, 0, 240
    mov     w21, #258
    pause_ms
    ready_for_cmd
    issue   0x1aa, 0x81a, 264
    mov     w21, #282
    ldr     w13, [x25, #0x10]
    cmp     w13, #0x1aa
    b.ne    ident_stop
    mov     w21, #288
    pause_ms
    ready_for_cmd
    mov     w21, #294
ident_stop:
    mov     w6, #1
    strh    w6, [x25, #0x2c]
    dsb     sy
    /* A posted disable may need time. Require two exact reads before recording a clean stop. */
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
3:  ldrh    w13, [x25, #0x2c]
    cmp     w13, #3
    b.ne    4f
    dsb     sy
    ldrh    w13, [x25, #0x2c]
    cmp     w13, #3
    b.eq    1f
4:  isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    5f
    subs    w16, w16, #1
    b.ne    3b
5:  add     w21, w21, #84
1:  ldr     w13, [x25, #0x30]
    and     w13, w13, w7
    cbz     w13, 2f
    str     w13, [x25, #0x30]
    dsb     sy
2:  str     w28, [x25, #8]
ident_masks:
    str     w26, [x25, #0x34]
    dsb     sy
    ldr     w13, [x25, #0x34]
    cmp     w13, w26
    b.ne    ident_dirty
    ldr     w13, [x25, #8]
    cmp     w13, w28
    b.ne    ident_dirty
    ldr     w13, [x25, #0x30]
    cmp     w13, w24
    b.ne    ident_dirty
    ldr     w13, [x25, #0x24]
    tst     w13, #3
    b.eq    ident_signal
ident_dirty:
    mov     w21, #306
ident_signal:
    str     w27, [x25, #0x38]
    dsb     sy
    ldr     w13, [x25, #0x38]
    cmp     w13, w27
    b.eq    restore_internal
    mov     w21, #306
    b       restore_internal
