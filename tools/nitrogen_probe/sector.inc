/* Check the MBR and the first exFAT boot sector, at the inherited high IO level, one-bit PIO. */
    mov     w21, #600
    ldrb    w13, [x25, #0x28]
    tst     w13, #2
    b.ne    ident_stop
    tbnz    w13, #5, ident_stop
    ldrh    w13, [x25, #0x3e]
    tbnz    w13, #12, ident_stop
    ldr     w13, [x25, #0x24]
    tbnz    w13, #11, ident_stop
    ldrh    w13, [x25, #0xc]
    tbnz    w13, #0, ident_stop
    ldrb    w13, [x25, #0x2e]
    cmp     w13, #15
    b.hs    ident_stop

    /* Keep a single response and a bounded CMD55/ACMD41 retry count. */
    .macro card_idle fail
    /* Command complete may precede the last clock edge. Keep output running while the lines settle. */
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
1:  ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.eq    2f
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    \fail
    subs    w16, w16, #1
    b.ne    1b
    b       \fail
2:  ldrh    w13, [x25, #0x2c]
    cmp     w13, #7
    b.ne    \fail
    ldrb    w13, [x25, #0x29]
    cmp     w13, #13
    b.ne    \fail
    ldr     w13, [x25, #0x240]
    cbnz    w13, \fail
    ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.ne    \fail
    ldr     w13, [x25, #0x30]
    cmp     w13, w24
    b.ne    \fail
    .endm
    .macro check_r1 fail
    ldr     w13, [x25, #0x10]
    mov     w6, #0xa000
    movk    w6, #0xfff9, lsl #16
    tst     w13, w6
    b.ne    \fail
    .endm

    mov     w15, #160
sector_ready:
    mov     w21, #606
    mov     w2, #10
sector_pause:  pause_ms
    subs    w2, w2, #1
    b.ne    sector_pause
    card_idle ident_stop
    issue   0, 0x371a, 612
    mov     w21, #630
    check_r1 ident_stop
    tbz     w13, #5, ident_stop
    mov     w21, #846
    card_idle ident_stop
    issue   0x40020000, 0x2902, 636
    mov     w21, #654
    ldr     w13, [x25, #0x10]
    tbz     w13, #17, ident_stop
    tbnz    w13, #24, ident_stop
    tbnz    w13, #31, sector_capacity
    mov     w21, #660
    subs    w15, w15, #1
    b.ne    sector_ready
    b       ident_stop

sector_capacity:
    mov     w21, #666
    tbz     w13, #30, ident_stop
    mov     w21, #852
    /* Let the final OCR response leave the lines idle before requesting R2. */
    pause_ms
    card_idle ident_stop
    issue   0, 0x209, 672, sector_r2_failure
    b       sector_after_r2
sector_r2_failure:
    /* A failed R2 has no data phase. Reset only the command path if it alone remains inhibited. */
    ldr     w13, [x25, #0x24]
    mov     w6, #0x307
    and     w6, w6, w13
    cmp     w6, #1
    b.ne    ident_stop
    ldrb    w13, [x25, #0x2f]
    cbnz    w13, ident_stop
    mov     w6, #2
    strb    w6, [x25, #0x2f]
    dsb     sy
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
sector_wait_reset:
    ldrb    w13, [x25, #0x2f]
    cbnz    w13, sector_wait_reset_tick
    ldr     w13, [x25, #0x24]
    tst     w13, #3
    b.eq    sector_cmd_recovered
sector_wait_reset_tick:
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    ident_stop
    subs    w16, w16, #1
    b.ne    sector_wait_reset
    b       ident_stop
sector_cmd_recovered:
    add     w21, w21, #192
    b       ident_stop
sector_after_r2:
    mov     w21, #690
    card_idle ident_stop
    issue   0, 0x31a, 696
    mov     w21, #714
    ldr     w13, [x25, #0x10]
    tst     w13, #0xe000
    b.ne    ident_stop
    and     w15, w13, #0xffff0000
    cbz     w15, ident_stop
    mov     w21, #858
    card_idle ident_stop
    issue   w15, 0x71a, 720
    mov     w21, #738
    check_r1 ident_stop
    /* Poll the selected card in transfer state before configuring a read. */
    mov     w2, #25
sector_select:
    pause_ms
    ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.eq    sector_selected
    subs    w2, w2, #1
    b.ne    sector_select
    b       ident_stop
sector_selected:
    card_idle ident_stop
    issue   w15, 0xd1a, 822
    mov     w21, #840
    check_r1 ident_stop
    and     w13, w13, #0x1f00
    cmp     w13, #0x900
    b.ne    ident_stop
    card_idle ident_stop

    /* Save block configuration, transfer mode and data timeout before enabling PIO. */
    ldr     w4, [x25, #4]
    ldrh    w13, [x25, #0xc]
    bfi     x4, x13, #32, #16
    ldrb    w13, [x25, #0x2e]
    bfi     x4, x13, #48, #8
sector_configure:
    mov     w21, #744
    mov     w6, #14
    strb    w6, [x25, #0x2e]
    mov     w6, #512
    strh    w6, [x25, #4]
    mov     w6, #1
    strh    w6, [x25, #6]
    mov     w6, #16
    strh    w6, [x25, #0xc]
    dsb     sy
    ldrh    w13, [x25, #0xc]
    cmp     w13, #16
    b.ne    sector_restore
    ldrh    w13, [x25, #4]
    cmp     w13, #512
    b.ne    sector_restore
    ldrh    w13, [x25, #6]
    cmp     w13, #1
    b.ne    sector_restore
    ldrb    w13, [x25, #0x2e]
    cmp     w13, #14
    b.ne    sector_restore
    card_idle sector_restore
    tbnz    x4, #56, sector_volume
    issue   0, 0x113a, 750, sector_restore
    b       sector_data
sector_volume:
    issue   2048, 0x113a, 750, sector_restore
sector_data:
    mov     w21, #768
    check_r1 sector_restore

    .macro data_event bit
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
1:  ldr     w13, [x25, #0x30]
    lsr     w6, w13, #15
    cbnz    w6, sector_restore
    tbnz    w13, #\bit, 2f
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    sector_restore
    subs    w16, w16, #1
    b.ne    1b
    b       sector_restore
2:  mov     w6, #(1 << \bit)
    str     w6, [x25, #0x30]
    dsb     sy
    .endm
    mov     w21, #774
    data_event 5
    mov     w21, #780
    ldr     w13, [x25, #0x24]
    tbz     w13, #11, sector_restore
    tbnz    x4, #56, volume_start
    /* Word 113 ends with LBA bits 15:0. Word 114 starts with bits 31:16. */
    mov     w2, wzr
    mov     w15, wzr
sector_fifo:
    ldr     w13, [x25, #0x20]
    cmp     w2, #113
    b.ne    1f
    lsr     w15, w13, #16
1:  cmp     w2, #114
    b.ne    2f
    bfi     w15, w13, #16, #16
2:  add     w2, w2, #1
    cmp     w2, #128
    b.lo    sector_fifo
    b       sector_complete
volume_start:
    /* Accumulate mismatches without stopping a PIO block part way. */
    mov     w2, wzr
    mov     w15, wzr
    .macro match_word index, low, high, mask=0
    cmp     w2, #\index
    b.ne    1f
    mov     w6, #\low
    movk    w6, #\high, lsl #16
    eor     w6, w13, w6
    .if \mask
    and     w6, w6, #\mask
    .endif
    orr     w15, w15, w6
1:
    .endm
volume_fifo:
    ldr     w13, [x25, #0x20]
    match_word 0, 0, 0x4500, 0xff000000
    match_word 1, 0x4658, 0x5441
    match_word 2, 0x2020, 0x20, 0xffffff
    match_word 16, 2048, 0
    match_word 17, 0, 0
    match_word 27, 0x709, 0, 0xffff
    add     w2, w2, #1
    cmp     w2, #128
    b.lo    volume_fifo
sector_complete:
    mov     w21, #786
    lsr     w2, w13, #16
    data_event 1
    mov     w21, #792
    mov     w16, #4096
sector_settle:
    ldr     w13, [x25, #0x24]
    orr     w6, w0, #0x1f00000
    cmp     w13, w6
    b.eq    sector_end
    subs    w16, w16, #1
    b.ne    sector_settle
    b       sector_restore
sector_end:
    card_idle sector_restore
    mov     w21, #798
    mov     w6, #0xaa55
    cmp     w2, w6
    b.ne    sector_restore
    tbnz    x4, #56, volume_checked
    mov     w21, #804
    cmp     w15, #2048
    b.ne    sector_restore
    orr     x4, x4, #(1 << 56)
    b       sector_configure
volume_checked:
    mov     w21, #888
    cbnz    w15, sector_restore
    mov     w21, #810
sector_restore:
    ubfx    x6, x4, #32, #16
    strh    w6, [x25, #0xc]
    strh    w4, [x25, #4]
    lsr     w6, w4, #16
    strh    w6, [x25, #6]
    ubfx    x6, x4, #48, #8
    strb    w6, [x25, #0x2e]
    dsb     sy
    ldrb    w13, [x25, #0x2e]
    cmp     w13, w6
    b.ne    sector_unconfirmed
    ldr     w13, [x25, #4]
    cmp     w13, w4
    b.ne    sector_unconfirmed
    ldrh    w13, [x25, #0xc]
    ubfx    x6, x4, #32, #16
    cmp     w13, w6
    b.eq    ident_stop
sector_unconfirmed:
    mov     w21, #816
    b       ident_stop
