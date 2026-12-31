// No data access outside the Image during the EL1 translation check. Interrupts remain masked.
.section .text
.global roundtrip
roundtrip:
    mrs x3, sctlr_el1
    mov x4, #0x1005
    tst x3, x4
    b.ne reject_map
    mrs x4, id_aa64mmfr0_el1
    ubfx x5, x4, #28, #4
    cbnz x5, reject_map
    and x4, x4, #15
    cmp x4, #5
    b.hi reject_map
    mrs x6, ttbr0_el1
    mrs x7, mair_el1
    mrs x8, tcr_el1
    dsb sy
    msr ttbr0_el1, x0
    movz x5, #0x44, lsl #16
    msr mair_el1, x5
    lsl x4, x4, #32
    mov x5, #0x3010
    movk x5, #0x80, lsl #16
    orr x4, x4, x5
    msr tcr_el1, x4
    isb
    tlbi vmalle1
    dsb sy
    isb
    orr x5, x3, #1
    msr sctlr_el1, x5
    isb
    mov w0, #48
    mrs x4, sctlr_el1
    tbz x4, #0, restore_map
    at s1e1w, x1
    isb
    mrs x4, par_el1
    tbnz x4, #0, restore_map
    ubfx x4, x4, #12, #36
    cmp x4, x1, lsr #12
    b.ne restore_map
    at s1e1r, x2
    isb
    mrs x4, par_el1
    tbz x4, #0, restore_map
    adr x4, roundtrip
    at s1e1w, x4
    isb
    mrs x4, par_el1
    tbz x4, #0, restore_map
    mov x4, #0x51ac
    str x4, [x1]
    dsb sy
    ldr x5, [x1]
    cmp x4, x5
    b.ne restore_map
    mov w0, #12
restore_map:
    dsb sy
    msr sctlr_el1, x3
    isb
    tlbi vmalle1
    dsb sy
    isb
    msr tcr_el1, x8
    msr mair_el1, x7
    msr ttbr0_el1, x6
    isb
    mrs x4, sctlr_el1
    cmp x4, x3
    b.ne reject_map
    ret
reject_map:
    mov w0, #36
    ret
