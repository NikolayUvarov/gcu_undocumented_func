    .macro end_ident condition
    .ifdef SDC2_POWERED
    \condition bus_after_cmd
    .else
    \condition restore_internal
    .endif
    .endm
/* SDCC2 only. CMD0 and CMD8 have no data phase. No power, DMA or transfer-mode writes. */
    mov     w21, #216
    mov     w13, #0x307
    tst     w24, w13
    end_ident b.ne
    ldrh    w13, [x25, #0x3e]
    tst     w13, #8
    end_ident b.ne
    ldrb    w13, [x25, #0x2f]
    cmp     w13, #0
    end_ident b.ne
    mov     w21, #222
    .ifdef SDC2_SECTOR
    mov     w7, #0x23
    movk    w7, #0x7f, lsl #16
    .else
    mov     w7, #1
    movk    w7, #15, lsl #16
    .endif
    ldr     w24, [x25, #0x30]
    lsr     w13, w24, #15
    cmp     w13, #0
    end_ident b.ne
    tst     w24, w7
    end_ident b.ne
    ldr     w26, [x25, #0x34]
    ldr     w27, [x25, #0x38]
    ldr     w28, [x25, #8]
    cmn     w26, #1
    end_ident b.eq
    cmn     w27, #1
    end_ident b.eq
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

    .macro classify stage, reason
    .if \stage == 234
    mov     w21, #\reason
    .endif
    .endm
    .macro ready_for_cmd stage
    /* Sample twice, one millisecond apart. A transient mismatch restarts the pair. */
    mov     w2, #12
    mov     w15, wzr
6:  mov     w21, #\stage
    pause_ms
    classify \stage, 312
    ldrh    w13, [x25, #0x2c]
    tbz     w13, #2, 7f
    classify \stage, 318
    cmp     w13, #7
    b.ne    7f
    classify \stage, 324
    ldrb    w13, [x25, #0x29]
    cmp     w13, w4
    b.ne    7f
    classify \stage, 330
    ldr     w13, [x25, #0x240]
    .ifdef SDC2_POWERED
    cbnz    w13, 7f
    .else
    cmp     w13, w8
    b.ne    7f
    .endif
    classify \stage, 336
    ldr     w13, [x25, #0x24]
    mov     w6, #0x307
    tst     w13, w6
    b.ne    7f
    classify \stage, 342
    tbz     w13, #24, 7f
    classify \stage, 348
    ubfx    w6, w13, #20, #4
    cmp     w6, #15
    b.ne    7f
    classify \stage, 354
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.ne    7f
    classify \stage, 360
    ldr     w13, [x25, #0x30]
    cmp     w13, w24
    b.ne    7f
    cbnz    w15, 9f
    mov     w15, #1
    mov     w21, #\stage
    b       8f
7:  mov     w15, wzr
8:  subs    w2, w2, #1
    b.ne    6b
    b       ident_stop
9:
    .endm

    .macro issue arg, cmd, code, failed=ident_stop
    mov     w21, #\code
    .ifc \arg,w15
    mov     w6, w15
    .else
    mov     w6, #\arg
    .endif
    str     w6, [x25, #8]
    dsb     sy
    ldr     w13, [x25, #8]
    cmp     w13, w6
    b.ne    \failed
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
    b.hs    \failed
    subs    w16, w16, #1
    b.ne    1b
    b       \failed
2:  add     w21, w21, #6
    tbnz    w13, #16, \failed
    add     w21, w21, #6
    b       \failed
3:  mov     w6, #1
    str     w6, [x25, #0x30]
    dsb     sy
    .endm

    mov     w21, #234
    mov     w6, #5
    strh    w6, [x25, #0x2c]
    dsb     sy
    ready_for_cmd 234
    issue   0, 0, 240
    ready_for_cmd 258
    issue   0x1aa, 0x81a, 264
    mov     w21, #282
    ldr     w13, [x25, #0x10]
    cmp     w13, #0x1aa
    b.ne    ident_stop
    ready_for_cmd 288
    .ifdef SDC2_SECTOR
    .include "sector.inc"
    .else
    mov     w21, #294
    .endif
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
5:
    .ifdef SDC2_SECTOR
    mov     w21, #396
    .else
    add     w21, w21, #162
    .endif
1:  ldr     w13, [x25, #0x30]
    and     w13, w13, w7
    cbz     w13, 2f
    str     w13, [x25, #0x30]
    dsb     sy
2:  str     w28, [x25, #8]
ident_masks:
    str     w26, [x25, #0x34]
    dsb     sy
    /* Keep the phase even on posted writes or a command inhibit after an error. */
    mov     w15, w21
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
ident_retry:
    mov     w21, #306
    ldr     w13, [x25, #0x34]
    cmp     w13, w26
    b.ne    ident_retry_wait
    mov     w21, #366
    ldr     w13, [x25, #8]
    cmp     w13, w28
    b.ne    ident_retry_wait
    mov     w21, #372
    ldr     w13, [x25, #0x30]
    cmp     w13, w24
    b.ne    ident_retry_wait
    mov     w21, #378
    ldr     w13, [x25, #0x24]
    tst     w13, #3
    b.ne    ident_retry_wait
    mov     w21, w15
    b       ident_signal
ident_retry_wait:
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    ident_diagnose
    subs    w16, w16, #1
    b.ne    ident_retry
ident_diagnose:
    .ifdef SDC2_SECTOR
    /* Preserve phase even when more than one status fails. */
    cmp     w15, #600
    b.lo    ident_signal
    mov     w6, #852
    cmp     w15, #720
    b.lo    sector_diagnosed
    mov     w6, #858
    cmp     w15, #750
    b.lo    sector_diagnosed
    cmp     w15, #822
    b.hs    sector_diagnosed
    mov     w6, #864
    cmp     w15, #786
    b.lo    sector_diagnosed
    mov     w6, #870
    cmp     w15, #810
    b.ne    sector_diagnosed
    mov     w6, #876
sector_diagnosed:
    cmp     w21, #378
    b.eq    sector_inhibit
    add     w6, w6, #30
sector_inhibit:
    mov     w21, w6
    b       ident_signal
    .endif
    /* A stop timeout and a second failure are distinct from an isolated inhibit. */
    cmp     w15, #396
    b.hs    ident_signal
    cmp     w21, #378
    b.ne    ident_signal
    cmp     w15, #240
    b.lo    ident_signal
    cmp     w15, #294
    b.hi    ident_signal
    add     w21, w15, #288
ident_signal:
    str     w27, [x25, #0x38]
    dsb     sy
    ldr     w13, [x25, #0x38]
    cmp     w13, w27
    end_ident b.eq
    mov     w21, #384
    end_ident b
