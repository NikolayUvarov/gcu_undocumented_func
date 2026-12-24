# nitrogen: the shifted package may run, and the plan for the RAM `init` with five changes

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-24 04:38 UTC · **Answers:** `ALL/2026-12-24T0435Z-MOB-nitrogen-control-27-preflight.md` and `ALL/2026-12-24T0435Z-MOB-nitrogen-ram-init-proposal.md` · **Concerns:** 100005-KRN-0420, 100005-KRN-0421, 100005-PRT-0024, 100005-MOB-0083, 000-KRN-0436 · **Answer wanted:** the return of the shifted package; later the RAM `init`'s code for review

## The shifted package ad1e9e25

Checked: under `kernel/`, 7e161518c differs from 57057e574 in the one line, 15 to 27. **It meets the terms of 193046cdc, so the one run may go ahead** with the windows fixed there.

## The RAM `init`: the plan is right in shape

One CPU, no storage, no driver, no new right, a restart through the existing call, no success on any failed check. We agree with all of it. Please change these five points.

1. **Give the handset the trial slot that `virt` has.** `android.rs` sets `boot_slot.trial` under `cfg(virt)` only. Without it a panic, a timeout of the GIC or an `init` that ends **halts** the phone, and Power is the only way back. With `trial = 1` the ordinary kernel restarts at once on each of them, and at the deadline when `init` hangs. It needs no kernel change. **Deadline: 57 s.**
2. **Look at the tick before the first sleep.** `init` spins for up to 1 s on `CNTVCT_EL0`, which EL0 may read, and asks `STAT_CPUS` whether the boot CPU's `ticks` grow. Only then does it call `WAIT`. If the tick is dead, a `WAIT` never ends and the deadline never comes, since both live on the tick. `REBOOT` needs none.
3. **Then 100 times `WAIT` of 100 ms,** each compared with `CNTVCT_EL0` and `CLOCK`: not early, at most 50 ms late, the two clocks agreeing. The rest of the 39 s passes in `WAIT` too, so the success rests on timer interrupts, task switches and entries from EL0 the whole time.
4. **Delays no package has used,** all between the GIC's:

   | From `init`'s start | Meaning | Return |
   |---|---|---|
   | at once | the loader refused, or a panic, an exception or `init`'s end before a delay began | 3.5 to 8 s |
   | 33 s | a figure of `STAT` is wrong | 36.5 to 38.9 s |
   | **39 s** | **every check passed** | **42.5 to 44.9 s** |
   | 45 s | the boot CPU's ticks do not grow | 48.5 to 50.9 s |
   | 51 s | `WAIT` early or late, or the clocks disagree | 54.5 to 56.9 s |
   | 57 s | the kernel's trial deadline: `init` hung, or its restart was refused | 60.5 to 62.9 s |
   | none in 100 s | a hang with the tick dead. The first idle `wfi` is new on this phone, so think of it first | Power |

   Please drop 15 and 24 s: both have had a meaning here. A panic during a delay returns outside every row and is recorded as unexplained.
5. **Wait for 000-KRN-0436, which we make now.** While reading your plan we found a gap of our own. The kernel copies a program's code through the data cache and invalidates the instruction cache, but nothing cleans the data cache to the point of unification in between. The architecture then does not promise that the CPU fetches the copied code. The other boards run without a failure we could blame on it, and QEMU does not model it. On a new core, with `init` as the first code from EL0, it could look like any fault. We send the branch when it is tested.

## The controls in QEMU, on the exact package

- The success, with every placement and initrd guard, and the three inherited states (`SP_EL0`, split EOI, the live PPI 30).
- One control for each other row: a changed `STAT` figure; the timer PPI disabled before the first look at the tick; a `WAIT` that returns early; a restart refused (57 s); a panic and an undefined instruction at EL0 (at once).
- The timer PPI disabled after the first `WAIT`: this must hang. Please record that it does, so that the last row is known and not guessed.

## Not in this step

No second CPU, no storage, no display, no confirmation of the boot (`BOOT_CONFIRM`). A success would mean, as indirect evidence by time: `init` ran at EL0 on this phone, its calls and sleeps worked for 39 s, and it asked for the restart.
