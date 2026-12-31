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
    .ifdef SDC2_SOURCE
    .set SDC2_VECTORS, 1
    .endif
    .ifdef SDC2_MAP
    .set SDC2_VECTORS, 1
    .endif
    .ifdef SDC2_VECTORS
    /* A synchronous abort in this RAM-only reader must reset instead of falling into stale vectors. */
    adr     x3, map_vectors
    mrs     x4, CurrentEL
    cmp     x4, #4
    b.eq    map_el1
    cmp     x4, #8
    b.ne    reset
    msr     vbar_el2, x3
    b       map_ready
map_el1:
    msr     vbar_el1, x3
map_ready:
    isb
    .ifdef MAP_FAULT_TEST
    udf     #0
    .endif
    .ifdef SDC2_SOURCE
    .ifdef SDC2_LINES
    b       read_supplies
check_source:
    .endif
    /* Check the two SDCC2 branches and their RCG2 on nitrogen. */
    movz    x5, #0x4000
    movk    x5, #0x11, lsl #16
    mov     w2, #6
    .macro stable off, saved
    ldr     \saved, [x5, #\off]
    dsb     sy
    cmn     \saved, #1
    b.eq    delay
    .endm
    .macro verify off, saved
    ldr     w13, [x5, #\off]
    dsb     sy
    cmp     w13, \saved
    b.ne    delay
    .endm
    stable  4, w6
    stable  8, w7
    stable  16, w8
    stable  20, w9
    stable  24, w10
    stable  28, w11
    stable  32, w12
    verify  32, w12
    verify  28, w11
    verify  24, w10
    verify  20, w9
    verify  16, w8
    verify  8, w7
    verify  4, w6
    .ifdef SDC2_RUNNING
    mov     w22, w6
    mov     w23, w7
    .endif
    mov     w2, #12
    mov     w13, #0x80000001
    and     w6, w6, w13
    and     w7, w7, w13
    mov     w14, #0x80000000
    cmp     w6, w14
    b.ne    delay
    cmp     w7, w14
    b.ne    delay
    mov     w2, #18
    cmp     w8, w14
    b.ne    delay
    mov     w2, #24
    mov     w13, #0x371f
    orr     w13, w13, #0x100000
    .ifdef SDC2_GATED
    /* Only replace the observed XO setting, preserving every unrelated bit. */
    and     w15, w9, w13
    cmp     w15, #1
    b.hi    delay
    bic     w15, w9, w13
    mov     w16, #0x2017
    orr     w15, w15, w16
    .macro field reg, saved, low
    bic     \reg, \saved, #255
    mov     w16, #\low
    orr     \reg, \reg, w16
    .endm
    field   w17, w10, 1
    field   w19, w11, 252
    field   w20, w12, 251
    .macro update cfg, m, n, d
    str     \m, [x5, #24]
    str     \n, [x5, #28]
    str     \d, [x5, #32]
    str     \cfg, [x5, #20]
    dsb     sy
    mov     w16, #1
    str     w16, [x5, #16]
    dsb     sy
    mov     w16, #4096
1:  ldr     w13, [x5, #16]
    tbz     w13, #0, 2f
    subs    w16, w16, #1
    b.ne    1b
    b       delay
2:  dsb     sy
    cmp     w13, w14
    b.ne    delay
    .endm
    .macro compare off, reg, fail
    ldr     w13, [x5, #\off]
    dsb     sy
    cmp     w13, \reg
    b.ne    \fail
    .endm
    .macro halted
    ldr     w13, [x5, #4]
    and     w13, w13, #0x80000001
    cmp     w13, w14
    b.ne    delay
    ldr     w13, [x5, #8]
    and     w13, w13, #0x80000001
    cmp     w13, w14
    b.ne    delay
    .endm
    mov     w2, #30
    update  w15, w17, w19, w20
    halted
    mov     w21, #36
    compare 20, w15, restore_source
    compare 24, w17, restore_source
    compare 28, w19, restore_source
    compare 32, w20, restore_source
    mov     w21, #48
    .ifdef SDC2_RUNNING
    /* Acquire AHB then APPS. Preserve non-gate fields and unwind even a timed-out enable. */
    .macro transition off, saved, enable, failure
    .if \enable
    orr     w13, \saved, #1
    mov     w24, #1
    .else
    mov     w13, \saved
    mov     w24, w14
    .endif
    str     w13, [x5, #\off]
    dsb     sy
    mov     w16, #4096
1:  ldr     w13, [x5, #\off]
    and     w13, w13, #0x80000001
    cmp     w13, w24
    b.eq    2f
    subs    w16, w16, #1
    b.ne    1b
    b       \failure
2:  dsb     sy
    .endm
    transition 8, w23, 1, drop_bus
    transition 4, w22, 1, drop_core
    mov     w21, #54
    movz    x25, #0x4000
    movk    x25, #0xc08, lsl #16
    /* SDHCI controls are read-only here, including on an unexpected state. */
    .macro snapshot
    ldr     w24, [x25, #0x24]
    ldrh    w26, [x25, #0x2c]
    ldrb    w27, [x25, #0x29]
    ldr     w28, [x25, #0x240]
    dsb     sy
    .endm
    snapshot
    mov     w0, w24
    mov     w3, w26
    mov     w4, w27
    mov     w8, w28
    snapshot
    cmp     w0, w24
    b.ne    drop_core
    cmp     w3, w26
    b.ne    drop_core
    cmp     w4, w27
    b.ne    drop_core
    cmp     w8, w28
    b.ne    drop_core
    tst     w24, #3
    b.ne    drop_core
    mov     w13, #0xffff
    cmp     w26, w13
    b.eq    drop_core
    cmp     w27, #255
    b.eq    drop_core
    cmn     w28, #1
    b.eq    drop_core
    .ifdef SDC2_LINES
    /* Classify the inherited divider and idle levels independently, with card output still off. */
    mov     w21, #60
    tbnz    w27, #0, drop_core
    tst     w28, #15
    b.ne    drop_core
    mov     w21, #66
    and     w13, w26, #15
    cmp     w13, #3
    b.ne    drop_core
    mov     w21, #72
    tbnz    w26, #4, drop_core
    mov     w21, #78
    tbnz    w26, #5, drop_core
    .ifdef SDC2_BIAS
    /* Require stable NORTH tile reads and recheck the host after a bounded settling interval. */
    mov     w21, #102
    movz    x29, #0xb000
    movk    x29, #0x399, lsl #16
    ldr     w30, [x29]
    dsb     sy
    cmn     w30, #1
    b.eq    drop_core
    mov     w16, #4096
1:  subs    w16, w16, #1
    b.ne    1b
    ldr     w13, [x29]
    dsb     sy
    cmp     w30, w13
    b.ne    drop_core
    snapshot
    cmp     w0, w24
    b.ne    drop_core
    cmp     w3, w26
    b.ne    drop_core
    cmp     w4, w27
    b.ne    drop_core
    cmp     w8, w28
    b.ne    drop_core
    .ifdef SDC2_PULL
    /* Only reproduce the low CMD and absent pull-ups of boot 19. No change to drive strength or CLK. */
    mov     w21, #108
    tbnz    w24, #24, drop_core
    tst     w30, #0x1ff
    b.eq    drop_core
    ubfx    w13, w30, #11, #2
    cmp     w13, #3
    b.eq    drop_core
    ubfx    w13, w30, #9, #2
    cmp     w13, #3
    b.eq    drop_core
    mov     w21, #114
    orr     w6, w30, #0x1e00
    str     w6, [x29]
    dsb     sy
    ldr     w13, [x29]
    cmp     w13, w6
    b.ne    restore_pad
    mov     w16, #8192
1:  subs    w16, w16, #1
    b.ne    1b
    ldr     w13, [x29]
    cmp     w13, w6
    b.ne    restore_pad
    mov     w21, #120
    .macro pad_snapshot
    snapshot
    eor     w13, w24, w0
    bic     w13, w13, #0x1f00000
    cbnz    w13, restore_pad
    cmp     w3, w26
    b.ne    restore_pad
    cmp     w4, w27
    b.ne    restore_pad
    cmp     w8, w28
    b.ne    restore_pad
    .endm
    pad_snapshot
    mov     w7, w24
    pad_snapshot
    cmp     w7, w24
    b.ne    restore_pad
    mov     w21, #126
    tbz     w24, #24, restore_pad
    mov     w21, #132
    ubfx    w13, w24, #20, #4
    cmp     w13, #15
    b.ne    restore_pad
    .ifdef SDC2_INTERNAL
    /* Halfword writes to CLOCK_CONTROL only. Never set the card clock or write the read-only stable bit. */
    .macro core_clk val, expected, fail, stop_bit=0
    strh    \val, [x25, #0x2c]
    dsb     sy
    .ifdef SDC2_SETTLE
    /* 150 ms by counter, plus a separate bound if that counter stalls. */
    mov     w16, #0x100000
    isb
    mrs     x17, cntvct_el0
    .else
    mov     w16, #4096
    .endif
1:  ldrh    w13, [x25, #0x2c]
    tbnz    w13, #2, \fail
    cmp     w13, \expected
    b.eq    2f
    .ifdef SDC2_SETTLE
    isb
    mrs     x19, cntvct_el0
    sub     x19, x19, x17
    cmp     x19, x20
    b.hs    3f
    .endif
    subs    w16, w16, #1
    b.ne    1b
3:
    .ifdef SDC2_CYCLE
    .if \stop_bit
    /* Only bit 1 may remain after the entire wait. Check again without writing it. */
    cmp     w13, #2
    b.ne    \fail
    dsb     sy
    ldrh    w13, [x25, #0x2c]
    cmp     w13, #2
    b.ne    \fail
    orr     w15, w15, #\stop_bit
    b       2f
    .endif
    .endif
    b       \fail
2:  dsb     sy
    .endm
    .ifdef SDC2_SETTLE
    mov     w20, #3
    umull   x20, w1, w20
    mov     w17, #20
    udiv    x20, x20, x17
    .endif
    mov     w21, #138
    .ifdef SDC2_CYCLE
    mov     w15, wzr
    .endif
    core_clk wzr, wzr, restore_internal, 1
    mov     w21, #150
    mov     w6, #1
    mov     w7, #3
    core_clk w6, w7, restore_internal
    mov     w21, #156
    snapshot
    cmp     w26, #3
    b.ne    restore_internal
    cmp     w27, w4
    b.ne    restore_internal
    cmp     w28, w8
    b.ne    restore_internal
    orr     w13, w0, #0x1f00000
    cmp     w24, w13
    b.ne    restore_internal
    .ifdef SDC2_BUS
    .include "bus.inc"
    .else
    .ifdef SDC2_IDENT
    .include "identify.inc"
    .else
    mov     w21, #162
    .endif
    .endif
restore_internal:
    .ifdef SDC2_SETTLE
    core_clk wzr, wzr, stop_unconfirmed, 2
    .else
    core_clk wzr, wzr, restore_internal_failed
    .endif
restore_fields:
    bic     w6, w3, #2
    core_clk w6, w3, restore_internal_failed
    .ifdef SDC2_CYCLE
    cmp     w21, #162
    b.ne    restore_pad
    cbz     w15, restore_pad
    mov     w21, #192
    mov     w16, #6
    madd    w21, w15, w16, w21
    .endif
    b       restore_pad
restore_internal_failed:
    .ifdef SDC2_SETTLE
    mov     w21, #186
    eor     w13, w13, w3
    cmp     w13, #2
    b.ne    restore_pad
    mov     w21, #192
    b       restore_pad
stop_unconfirmed:
    /* Restore only from a disabled clock. Report an asserted stable flag separately. */
    mov     w21, #168
    mov     w16, #0x3d
    tst     w13, w16
    b.ne    restore_pad
    mov     w21, #174
    cmp     w13, #2
    b.ne    restore_fields
    mov     w21, #180
    b       restore_fields
    .else
    mov     w21, #168
    .endif
    .else
    mov     w21, #138
    .endif
restore_pad:
    ldr     w13, [x29]
    bic     w13, w13, #0x1e00
    and     w16, w30, #0x1e00
    orr     w13, w13, w16
    str     w13, [x29]
    dsb     sy
    ldr     w13, [x29]
    cmp     w13, w30
    b.eq    drop_core
    mov     w21, #144
    b       drop_core
    .else
    mov     w21, #108
    ubfx    w13, w30, #11, #2
    cmp     w13, #3
    b.ne    pad_data
    add     w21, w21, #12
pad_data:
    ubfx    w13, w30, #9, #2
    cmp     w13, #3
    b.ne    pad_cmd
    add     w21, w21, #24
pad_cmd:
    tbz     w24, #24, drop_core
    add     w21, w21, #6
    .endif
    .else
    mov     w21, #102
    lsr     w13, w26, #6
    cbz     w13, clock_class
    mov     w21, #126
    cmp     w13, #4
    b.eq    clock_class
    mov     w21, #150
clock_class:
    tbz     w24, #24, drop_core
    add     w21, w21, #6
    tbz     w24, #20, drop_core
    add     w21, w21, #6
    ubfx    w13, w24, #20, #4
    cmp     w13, #15
    b.ne    drop_core
    add     w21, w21, #6
    .endif
    .else
    /* Encode the full clock nibble separately from pending power transitions or an active power request. */
    mov     w21, #102
    tbnz    w27, #0, drop_core
    mov     w21, #108
    tst     w28, #15
    b.ne    drop_core
    and     w13, w26, #15
    mov     w21, #60
    cmp     w13, #4
    b.lo    encode_clock
    mov     w21, #90
encode_clock:
    mov     w16, #6
    madd    w21, w13, w16, w21
    .endif
drop_core:
    transition 4, w22, 0, reset
drop_bus:
    transition 8, w23, 0, reset
    halted
    /* CLK_OFF may precede the settled branch word or ROOT_OFF. Refuse a pending update. */
    .macro settle off, saved, code
    mov     w2, #\code
    mov     w16, #4096
1:  ldr     w13, [x5, #\off]
    dsb     sy
    tbnz    w13, #0, reset
    cmp     w13, \saved
    b.eq    2f
    subs    w16, w16, #1
    b.ne    1b
    b       delay
2:
    .endm
    settle  4, w22, 84
    settle  8, w23, 90
    settle  16, w14, 96
    halted
    .endif
restore_source:
    mov     w2, #42
    update  w9, w10, w11, w12
    halted
    compare 20, w9, delay
    compare 24, w10, delay
    compare 28, w11, delay
    compare 32, w12, delay
    mov     w2, w21
    b       delay
    .else
    and     w9, w9, w13
    cbz     w9, delay
    cmp     w9, #1
    b.eq    delay
    mov     w2, #30
    mov     w13, #0x2017
    cmp     w9, w13
    b.eq    source_400
    mov     w13, #0x201f
    cmp     w9, w13
    b.ne    delay
    mov     w13, #0xe903
    movk    w13, #0xe6, lsl #16
    mov     w14, #42
    b       compare_mnd
source_400:
    mov     w13, #0xfc01
    movk    w13, #0xfb, lsl #16
    mov     w14, #48
compare_mnd:
    mov     w2, #36
    and     w10, w10, #255
    bfi     w10, w11, #8, #8
    bfi     w10, w12, #16, #8
    cmp     w10, w13
    csel    w2, w14, w2, eq
    b       delay
    .endif
    .endif
    .ifdef SDC2_MAP
read_supplies:
    /* Only the v3 observer image can submit peripheral reads. */
    movz    x5, #0xf000
    movk    x5, #0x800, lsl #16
    mov     w2, #12
    .macro sample addr, off
    ldr     w6, [\addr, #\off]
    dsb     sy
    ldr     w7, [\addr, #\off]
    dsb     sy
    cmp     w6, w7
    b.ne    delay
    cmn     w6, #1
    b.eq    delay
    .endm
    sample  x5, 0
    mov     w2, #6
    .ifdef SDC2_OWNERS
    mov     w8, #0x30000000
    cmp     w6, w8
    b.lo    delay
    mov     w8, #0x50000000
    cmp     w6, w8
    b.hs    delay
    mov     w2, #12
    add     x9, x5, #0x800
    mov     w10, #512
    mov     w13, wzr
    .else
    mov     w8, #0x20010000
    cmp     w6, w8
    b.lo    delay
    mov     w8, #0x70000000
    cmp     w6, w8
    b.hs    delay
    mov     w2, #12
    add     x9, x5, #0x800
    mov     w10, #512
    mov     w11, #30
    mov     w8, #0x30000000
    cmp     w6, w8
    b.lo    scan_map
    mov     w11, #36
    mov     w8, #0x50000000
    cmp     w6, w8
    b.lo    scan_map
    mov     w11, #42
    sample  x5, 4
    and     w10, w6, #0x7ff
    cbz     w10, delay
    cmp     w10, #448
    b.hi    delay
    add     x9, x5, #0x900
    .endif
scan_map:
    mov     w12, wzr
map_word:
    sample  x9, 0
    ubfx    w6, w6, #8, #12
    cmp     w6, #0x341
    b.ne    map_l5
    .ifdef SDC2_OWNERS
    tst     w12, #1
    cinc    w13, w13, ne
    mov     w14, w10
    .endif
    orr     w12, w12, #1
map_l5:
    cmp     w6, #0x344
    b.ne    map_next
    .ifdef SDC2_OWNERS
    tst     w12, #2
    cinc    w13, w13, ne
    mov     w15, w10
    .endif
    orr     w12, w12, #2
map_next:
    add     x9, x9, #4
    subs    w10, w10, #1
    b.ne    map_word
    .ifdef SDC2_OWNERS
    mov     w2, #18
    cmp     w12, #3
    b.ne    delay
    cbnz    w13, delay
    /* Descending counters 512..1 correspond to APIDs 0..511. Channel 511 is reserved. */
    cmp     w14, #1
    b.eq    delay
    cmp     w15, #1
    b.eq    delay
    mov     w2, #12
    .ifdef SDC2_OBSERVER
    /* EE 0, channel i at observer base + i * 0x8000. Counters are 512 - i. */
    mov     x9, #0x0a400000
    sub     x14, x9, x14, lsl #15
    sub     x15, x9, x15, lsl #15
    /* Observer reads only. The voltage pair is little endian. */
    .macro read_byte addr, reg, last=0
    mov     w8, #0x08000000
    add     w8, w8, #((\reg << 4) + \last)
    str     w8, [\addr]
    dsb     sy
    mov     w10, #4096
1:
    ldr     w6, [\addr, #8]
    tst     w6, #14
    b.ne    delay
    tbnz    w6, #0, 2f
    subs    w10, w10, #1
    b.ne    1b
    b       delay
2:
    dsb     sy
    ldr     w6, [\addr, #0x18]
    .if \last
    and     w6, w6, #65535
    .else
    and     w6, w6, #255
    .endif
    .endm
    .macro check_type addr
    read_byte \addr, 0x04
    cmp     w6, #4
    b.eq    3f
    cmp     w6, #0x21
    b.ne    delay
3:
    .endm
    .macro check_enable addr
    read_byte \addr, 0x46
    cmp     w6, #255
    b.eq    delay
    mov     w11, w6
    read_byte \addr, 0x46
    cmp     w6, w11
    b.ne    delay
    .endm
    .ifdef SDC2_SETPOINT
    .macro check_pldo addr
    read_byte \addr, 4
    cmp     w6, #4
    b.ne    delay
    read_byte \addr, 5
    cmp     w6, #0x46
    b.eq    4f
    cmp     w6, #0x47
    b.eq    4f
    cmp     w6, #0x49
    b.ne    delay
4:
    .endm
    .macro setting addr
    check_enable \addr
    tbz     w6, #7, delay
    read_byte \addr, 0x40, 1
    mov     w11, w6
    read_byte \addr, 0x40, 1
    cmp     w6, w11
    b.ne    delay
    cmp     w6, #1504
    b.lo    delay
    cmp     w6, #3544
    b.hi    delay
    tst     w6, #7
    b.ne    delay
    .endm
    mov     w2, #24
    check_pldo x14
    check_pldo x15
    mov     w2, #30
    setting x14
    mov     w12, w6
    setting x15
    mov     w2, #36
    .ifdef SDC2_LINES
    cmp     w12, #2960
    b.ne    delay
    cmp     w6, #2960
    b.ne    delay
    b       check_source
    .else
    .ifdef SDC2_BAND
    cmp     w6, #2700
    b.lo    delay
    mov     w2, #42
    cmp     w12, #1800
    b.eq    delay
    mov     w2, #48
    cmp     w12, #2700
    b.lo    delay
    mov     w2, #54
    cmp     w12, w6
    b.ne    delay
    mov     w2, #60
    cmp     w6, #2800
    b.eq    delay
    mov     w2, #66
    cmp     w6, #2960
    b.eq    delay
    mov     w2, #72
    cmp     w6, #3000
    b.eq    delay
    mov     w2, #78
    .else
    cmp     w6, #2952
    b.ne    delay
    mov     w2, #42
    cmp     w12, #1800
    b.eq    delay
    mov     w2, #48
    cmp     w12, #2952
    b.eq    delay
    mov     w2, #54
    .endif
    .endif
    .else
    mov     w2, #24
    check_type x14
    check_type x15
    mov     w2, #30
    check_enable x14
    mov     w12, w6
    check_enable x15
    mov     w2, #36
    tbz     w12, #7, l5_bit
    add     w2, w2, #6
l5_bit:
    tbz     w6, #7, delay
    add     w2, w2, #12
    .endif
    .else
    movz    x9, #0xaf00
    movk    x9, #0x800, lsl #16
    sub     x14, x9, x14, lsl #2
    sub     x15, x9, x15, lsl #2
    sample  x14, 0
    and     w12, w6, #7
    sample  x15, 0
    mov     w2, #24
    cbnz    w12, owner_l5
    add     w2, w2, #6
owner_l5:
    tst     w6, #7
    b.ne    delay
    add     w2, w2, #12
    .endif
    .else
    mov     w2, #18
    cbz     w12, delay
    mov     w2, #24
    cmp     w12, #3
    b.ne    delay
    mov     w2, w11
    .endif
    b       delay
    .endif
    .else
    .ifdef SDC2_PADS
    /* Nitrogen TLMM NORTH only. No pad, gate or controller writes. */
    movz    x5, #0x6000
    movk    x5, #0x393, lsl #16
    movz    x6, #0xb000
    movk    x6, #0x399, lsl #16
    ldr     w7, [x5]
    ldr     w8, [x5, #4]
    ldr     w9, [x6]
    dsb     sy
    ldr     w10, [x5]
    ldr     w11, [x5, #4]
    ldr     w12, [x6]
    dsb     sy
    cmp     w7, w10
    b.ne    reset
    cmp     w8, w11
    b.ne    reset
    cmp     w9, w12
    b.ne    reset
    cmn     w7, #1
    b.eq    reset
    cmn     w8, #1
    b.eq    reset
    cmn     w9, #1
    b.eq    reset
    /* GPIO54 must be an input in GPIO mode, without guessing card polarity. */
    mov     w2, #6
    mov     w10, #0x23c
    tst     w7, w10
    b.ne    delay
    /* Compare just CLK, CMD and DATA bias and drive fields with the two DT profiles. */
    mov     w2, #12
    mov     w10, #0xdfff
    and     w9, w9, w10
    mov     w10, #0x1e00
    cmp     w9, w10
    b.eq    pad_level
    add     w2, w2, #12
    mov     w10, #0x1fe4
    cmp     w9, w10
    b.eq    pad_level
    add     w2, w2, #12
pad_level:
    tbz     w8, #0, delay
    add     w2, w2, #6
    b       delay
    .else
    .ifdef SDC2_POWER
    .set    SDC2_HOST, 1
    .endif
    .ifdef SDC2_HOST
    /* Only the two GCC branch enable bits are writable. Leave active or ambiguous branches alone. */
    mov     w2, #6
    movz    x5, #0x4000
    movk    x5, #0x11, lsl #16
    ldr     w6, [x5, #8]
    ldr     w7, [x5, #4]
    dsb     sy
    ldr     w8, [x5, #8]
    ldr     w9, [x5, #4]
    cmp     w6, w8
    b.ne    delay
    cmp     w7, w9
    b.ne    delay
    mov     w10, #0x80000001
    mov     w11, #0x80000000
    and     w8, w6, w10
    and     w9, w7, w10
    cmp     w8, w11
    b.ne    delay
    cmp     w9, w11
    b.ne    delay

    .macro gate off, saved, failure
    orr     w8, \saved, #1
    str     w8, [x5, #\off]
    dsb     sy
    mov     w12, #4096
1:  ldr     w8, [x5, #\off]
    and     w8, w8, w10
    cmp     w8, #1
    b.eq    2f
    subs    w12, w12, #1
    b.ne    1b
    b       \failure
2:
    .endm

    mov     w2, #12
    gate    8, w6, release_ahb
    gate    4, w7, release_apps
    /* Read no command, data, response or interrupt acknowledgement registers. */
    mov     w2, #18
    movz    x13, #0x4000
    movk    x13, #0xc08, lsl #16
    ldr     w14, [x13, #0x40]
    ldr     w15, [x13, #0x24]
    ldrb    w16, [x13, #0x29]
    .ifdef SDC2_POWER
    movz    x17, #0xb000
    movk    x17, #0x399, lsl #16
    ldr     w3, [x13, #0x240]
    ldr     w4, [x13, #0x20c]
    ldr     w0, [x17]
    .endif
    dsb     sy
    ldr     w8, [x13, #0x40]
    ldr     w9, [x13, #0x24]
    ldrb    w12, [x13, #0x29]
    .ifdef SDC2_POWER
    ldr     w19, [x13, #0x240]
    ldr     w20, [x13, #0x20c]
    ldr     w17, [x17]
    .endif
    dsb     sy
    cmp     w14, w8
    b.ne    release_apps
    cmp     w15, w9
    b.ne    release_apps
    cmp     w16, w12
    b.ne    release_apps
    cbz     w14, release_apps
    cmn     w14, #1
    b.eq    release_apps
    tst     w15, #3
    b.ne    release_apps
    cmp     w16, #255
    b.eq    release_apps
    .ifdef SDC2_POWER
    cmp     w3, w19
    b.ne    release_apps
    cmp     w4, w20
    b.ne    release_apps
    cmp     w0, w17
    b.ne    release_apps
    cmn     w3, #1
    b.eq    release_apps
    cmn     w4, #1
    b.eq    release_apps
    cmn     w0, #1
    b.eq    release_apps
    mov     w2, #24
    tbnz    w16, #0, release_apps
    tst     w3, #15
    b.ne    release_apps
    mov     w2, #30
    tbnz    w4, #15, release_apps
    mov     w2, #36
    mov     w8, #0xdfff
    tst     w0, w8
    b.eq    release_apps
    mov     w2, #42
    .else
    mov     w2, #24
    tbz     w16, #0, release_apps
    mov     w2, #30
    .endif

    /* Release only the gates acquired here, in reverse order. */
    .macro release off, saved
    str     \saved, [x5, #\off]
    dsb     sy
    mov     w12, #4096
1:  ldr     w8, [x5, #\off]
    and     w8, w8, w10
    cmp     w8, w11
    b.eq    2f
    subs    w12, w12, #1
    b.ne    1b
    mov     w2, wzr
2:
    .endm
release_apps:
    release 4, w7
release_ahb:
    release 8, w6
    cbz     w2, reset
    b       delay
    .else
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
    .else
    mov     w2, #WAIT_SECONDS
    .endif
    .endif
    .endif
    .endif
delay:
    .ifdef SDC2_BUS
    .set SHORT_DELAY, 1
    .endif
    .ifdef SDC2_IDENT
    .set SHORT_DELAY, 1
    .endif
    .ifdef SHORT_DELAY
    /* Collapse inherited refusals into a short wait, keeping command stages distinct. */
    cmp     w2, #216
    b.hs    1f
    mov     w2, #6
    b       2f
1:  sub     w2, w2, #204
2:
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
    .ifdef SDC2_VECTORS
    .balign 2048, 0
map_vectors:
    .rept 16
    b       reset
    .space 124
    .endr
    .endif
    .balign 4096, 0
image_end:
