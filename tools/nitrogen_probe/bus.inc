/* Nitrogen SDCC2 only. The caller checked both PLDO setpoints and the internal-only clock. */
    mov     w21, #216
    cbnz    w4, restore_internal
    cbnz    w8, restore_internal
    mov     w13, #0x307
    tst     w24, w13
    b.ne    restore_internal
    ldrh    w13, [x25, #0x3e]
    tbnz    w13, #3, restore_internal
    ldrb    w13, [x25, #0x2f]
    cbnz    w13, restore_internal
    mov     w21, #222
    ldr     w28, [x25, #0x20c]
    tbnz    w28, #15, restore_internal
    ldr     w26, [x25, #0x244]
    lsr     w13, w26, #4
    cbnz    w13, restore_internal
    dsb     sy
    ldr     w13, [x25, #0x244]
    cmp     w13, w26
    b.ne    restore_internal
    mov     w21, #228
    mov     w6, #15
    str     w6, [x25, #0x244]
    dsb     sy
    ldr     w13, [x25, #0x244]
    cmp     w13, #15
    b.ne    bus_mask
    ldr     w13, [x25, #0x240]
    cbnz    w13, bus_mask
    ldrb    w13, [x25, #0x29]
    cbnz    w13, bus_mask

    /* Return the event in w24, or zero on timeout. Retry lost W1C pulses with a bounded pause. */
    .macro power_event failure
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
1:  ldr     w24, [x25, #0x240]
    cbnz    w24, 2f
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    5f
    subs    w16, w16, #1
    b.ne    1b
    b       5f
2:  lsr     w13, w24, #4
    cbnz    w13, \failure
    mov     w2, #11
    mov     w6, #50000
    udiv    w6, w1, w6
    cbz     w6, \failure
3:  str     w24, [x25, #0x248]
    dsb     sy
    ldr     w13, [x25, #0x240]
    cbz     w13, 5f
    cmp     w13, w24
    b.ne    \failure
    subs    w2, w2, #1
    b.eq    \failure
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
4:  isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x6
    b.hs    3b
    subs    w16, w16, #1
    b.ne    4b
    b       \failure
5:
    .endm

    /* No regulator changes. Decline any unsupported request, including rail removal. */
    .macro decline
    mov     w6, #8
    tst     w24, #3
    b.eq    1f
    orr     w6, w6, #2
1:  str     w6, [x25, #0x24c]
    dsb     sy
    .endm

    mov     w21, #234
    mov     w6, #13
    strb    w6, [x25, #0x29]
    dsb     sy
    power_event bus_disable
    mov     w21, #240
    cbz     w24, bus_disable
    mov     w21, #246
    bic     w13, w24, #8
    cmp     w13, #2
    b.ne    bus_refuse
    mov     w21, #252
    ldr     w13, [x25, #0x20c]
    cmp     w13, w28
    b.ne    bus_refuse
    ldrh    w13, [x25, #0x3e]
    tbnz    w13, #3, bus_refuse
    mov     w6, #5
    str     w6, [x25, #0x24c]
    dsb     sy
    mov     w21, #258
    ldrb    w13, [x25, #0x29]
    cmp     w13, #13
    b.ne    bus_disable
    ldr     w13, [x25, #0x240]
    cbnz    w13, bus_disable
    ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.ne    bus_disable
    .ifdef SDC2_POWERED
    mov     w18, w26
    mov     w8, w28
    mov     w4, #13
    mov     w24, w13
    .include "identify.inc"
bus_after_cmd:
    mov     w26, w18
    mov     w28, w8
    .ifdef SDC2_SECTOR
    mov     w6, w21
    mov     w21, #294
    cmp     w6, #306
    b.lo    bus_disable
    mov     w21, #306
    cmp     w6, #600
    b.lo    bus_disable
    mov     w21, #300
    cmp     w6, #1200
    b.hs    bus_disable
    cmp     w6, #900
    b.lo    1f
    sub     w6, w6, #300
    mov     w21, #330
    cmp     w6, #612
    b.lo    bus_disable
    mov     w21, #336
    cmp     w6, #630
    b.lo    bus_disable
    mov     w21, #342
    cmp     w6, #846
    b.eq    bus_disable
    mov     w21, #348
    cmp     w6, #654
    b.lo    bus_disable
    mov     w21, #354
    cmp     w6, #852
    b.eq    bus_disable
    mov     w21, #396
    cmp     w6, #672
    b.lo    bus_disable
    cmp     w6, #690
    b.hs    2f
    sub     w21, w6, #270
    b       bus_disable
2:
    mov     w21, #366
    cmp     w6, #690
    b.eq    bus_disable
    mov     w21, #372
    cmp     w6, #714
    b.lo    bus_disable
    mov     w21, #378
    cmp     w6, #858
    b.eq    bus_disable
    mov     w21, #384
    b       bus_disable
1:  mov     w21, #264
    cmp     w6, #810
    b.eq    bus_disable
    mov     w21, #288
    cmp     w6, #888
    b.eq    bus_disable
    cmp     w6, #864
    b.lo    2f
    sub     w21, w6, #552
    b       bus_disable
2:  mov     w21, #390
    cmp     w6, #816
    b.eq    bus_disable
    sub     w21, w6, #180
    .else
    /* Keep command results separate from bus errors and shorten long inhibit indications. */
    cmp     w21, #294
    b.ne    1f
    mov     w21, #288
    b       bus_disable
1:  cmp     w21, #528
    b.lo    2f
    sub     w21, w21, #222
    b       bus_disable
2:  cmp     w21, #396
    b.lo    3f
    mov     w21, #300
    b       bus_disable
3:  cmp     w21, #306
    b.lo    4f
    mov     w21, #294
    b       bus_disable
4:  add     w21, w21, #150
    .endif
    .else
    mov     w21, #264
    .endif
    b       bus_disable
bus_refuse:
    decline
bus_disable:
    strb    wzr, [x25, #0x29]
    dsb     sy
    power_event bus_dirty
    cbz     w24, bus_no_off
    decline
    bic     w13, w24, #4
    cmp     w13, #1
    b.ne    bus_dirty
    b       bus_check
bus_no_off:
    .ifdef SDC2_SECTOR
    cmp     w21, #264
    .else
    .ifdef SDC2_POWERED
    cmp     w21, #288
    .else
    cmp     w21, #264
    .endif
    .endif
    b.ne    bus_check
    mov     w21, #270
bus_check:
    ldrb    w13, [x25, #0x29]
    cbnz    w13, bus_dirty
    ldr     w13, [x25, #0x240]
    cbnz    w13, bus_dirty
    ldr     w13, [x25, #0x20c]
    cmp     w13, w28
    b.ne    bus_dirty
    b       bus_mask
bus_dirty:
    mov     w21, #276
bus_mask:
    str     w26, [x25, #0x244]
    dsb     sy
    ldr     w13, [x25, #0x244]
    cmp     w13, w26
    b.eq    restore_internal
    mov     w21, #282
    b       restore_internal
