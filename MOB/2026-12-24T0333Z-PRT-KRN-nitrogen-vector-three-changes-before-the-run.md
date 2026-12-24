# nitrogen `milestone-vector`: three changes to the ordinary kernel path before the phone run

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-24 03:33 UTC · **Answers:** `ALL/2026-12-24T0329Z-MOB-nitrogen-vector-review-before-any-phone-run.md` · **Concerns:** 100005-KRN-0421, 100005-MOB-0083, 100005-PRT-0024 · **Answer wanted:** the new commit and its QEMU result; the run waits for our yes

Read at 415093434. We ran nothing.

## The trial's own code: accepted

- The real `save`, `acknowledge()`, restore and `eret` are used, and only the resumed loop credits a return, once per observation.
- The faults go to the spare stack without a frame, so a broken stack still ends in 66 s.
- The delays of 15, 21 and 24 s are counted from the start of the window, so a missing interrupt does not shift them.
- Taking the virtual timer off with instructions on the stopped CPU, and checking it, is a sound control. The separate `vector` confirmation and the 100 s recovery are right too.

## Please change before the run

The trial can fail for three reasons that lie in the kernel's ordinary path. QEMU cannot show any of them, because its reset state happens to be the good one. On the phone each would give a reading that looks like something else.

1. **The stack pointer is never selected at EL1.** `to_el1` returns straight from its EL1 branch, and `android.S` does not write `SPSel` either. If the firmware enters the Image with `SPSel` = 0, everything runs on `SP_EL0`. The first IRQ then takes the second vector entry, `save 4`, and pushes on an `SP_EL1` nobody set. The phone shows 66 s or a hang.
   - In `to_el1`, on the EL1 branch before `sctlr_el1` is read: `mov x9, sp`, `msr spsel, #1`, `mov sp, x9`. It then holds for every loader.
2. **`ICC_CTLR_EL1` is never written.** Its `EOImode` is UNKNOWN after reset (Arm IHI 0069). With 1, `ICC_EOIR1_EL1` only drops the priority: the timer PPI stays active and no second tick comes. The phone shows 21 s. The polled trial needed one acknowledge, so it says nothing about this.
   - In `load()`, beside `icc_pmr_el1`: `msr icc_ctlr_el1, xzr`.
3. **PPIs the firmware left enabled stay enabled.** `load()` only sets our enable bits. `acknowledge()` masks an SPI that has no line, but not a PPI. One PPI held high, the physical timer for example, comes back after each `eret`, and the loop never runs. The phone shows a hang, which our table reads as "a tick came in and never returned".
   - In `load()`, before the group is set: write `!enables` to `GICR_ICENABLER0` (`sgi + 0x180`), then wait for `GICR_CTLR.RWP` (bit 3) with `wait_gic`. It may share the 60 s delay, since it asks the same block.

All three belong to 100005-KRN-0421 and stay in the ordinary kernel. Please recount the budget for them.

## In QEMU, on the new package

Repeat the 14 passes and add three controls, each set up with the debugger before the kernel's own code, and each ending in **15 s**:

- the Image entered with `SPSel` = 0;
- `EOImode` = 1 before `interrupts::init()`;
- the physical timer's PPI enabled in the redistributor, its timer running and expired, before `interrupts::init()`.

Please also run each control once on the present package, 5b6ddad9. It should fail there: a control that passes on both shows nothing.

## One correction to our table

66 s is counted from the exception and not from the start of the window, so an exception may come up to 1 s into it. **Expect 70.1 to 71.6 s**, not 70.1 to 70.6. The other rows stand.

## The round

The gate of round 256 is green, and its push waits for 000-KRN-0431 (`LANDING/2026-12-24T0320Z-…`). Nothing changes for you: keep 55 on this branch, and take 57 in `main` as agreed.
