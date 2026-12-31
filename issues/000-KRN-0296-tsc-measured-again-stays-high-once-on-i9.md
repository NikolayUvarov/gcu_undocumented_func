# 000-KRN-0296 — "TSC measured again" found the second measure as high as the first, once on i9

**Type:** kernel clock (`kernel/src/arch/x86_64`), test (`tests/qemu_smoke.py`, `clock_suite`) · **Owner:** `KRN` (the kernel session) · **Priority:** P2 · **Status:** open (2026-11-28) · **Blocked by:** — · **Main task:** — (for [000-KRN-0100](../issues-done/000-KRN-0100-the-tsc-measured-again.done)'s check) · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 184's gate (`r184b`, candidate f4b6fc6148, 2026-11-28): "x86: TSC measured again" failed on i9 in 22 s. It passed when run again alone on x32 in 49 s. Neither request in the candidate touched the kernel's clock (the `a64` crate and a fuzzer of the key file).

**What failed.** `clock_suite`:
- It boots the test kernel `tsc-skew-test`, whose first TSC measure is 9% high: 3875 MHz here.
- It checks that the kernel measured the rate again on the ACPI PM timer, lower by more than 4%.
- The second measure was 3846 MHz, 0.75% lower: `assert was / measured > 1.04` failed with (3875, 3846).

**What it may be.**
- **The second measure was stretched as the first was.** i9's host has stretched short windows before: a 10 ms sleep took 47 ms (KRN's message of 2026-11-10 on `internal-dev-messages`), and the first measure here is 9% high by design. If the PM timer's window was stretched too, both measures agree, and the check cannot tell.
- **The second measure did not happen** before `time` was read at 10 s, and `TSC HZ` still showed the first.

The log (`logs/r184b/i9-11` on i9) tells which: whether `CLOCK` reported a second measure, and when.

## Plan

1. **Read the run's lines:** `dmesg -s kernel` for the second measure's line and its time.
2. **If it was measured and stretched:** the check names what it compares. It reads the measure's own window (PM timer ticks against TSC ticks) from the line and asserts on the rate it implies. A host that stretched both windows then fails with that said, instead of a bare ratio.
3. **If it was not measured:** the measure's trigger is mended in the kernel, and the check waits for the line, not 10 s.
4. **Repeat the group** ten times on i9 beside a busy lane.

## Acceptance criteria

- [x] The cause named from the run's lines (below, 2026-11-30): i9's raw TSC, which TCG gives the guest, is not WSL2's clock.
- [x] The mend (changed 2026-11-30, as the cause is the host and not the measure): the gate keeps "x86: TSC measured again" and "x86: network, TLS and Effector" off i9 (`KEPT_OFF`), and `tests/land_test.py` says so. Neither the check nor the kernel is changed, and both groups still run in full on the other lanes.
- [ ] Three gates in a row with both groups on lanes other than i9, without a clock failure.

## Related

- [000-KRN-0100](../issues-done/000-KRN-0100-the-tsc-measured-again.done) (the measure again on the PM timer), [000-KRN-0293](../issues-done/000-KRN-0293-the-boot-logs-journal-stops-saving-in-the-usb-image-check.done) (the other group that failed on i9 in the same gate).

## Ten runs on i9 (2026-11-29)

"x86: TSC measured again" ten times in a row on i9 (`main` 712ba7a1be, gate `check-712ba7a1-rep`, `logs/check-712ba7a1-rep/i9-03` to `-12`). Other lanes ran groups of their own meanwhile.

- **8 passed, 2 failed.**
- **Run 2 (22 s):** `was / measured` failed with (3914, 3906), as in round 184: the second measure as high as the first.
- **Run 3 (52 s):** the first check passed (4222 to 3789 MHz). Then the guest's clock over 30 s was 1.030 of the host's, past the 3% bound.
- **The first measure** ranged from 3914 to 4222 MHz across runs: i9's 50 ms windows stretch by different amounts. When the PM timer's ticks over the same seconds stretch too, the two measures agree, as in run 2.

So the check fails on a host that stretches both clocks, and the plan's step 2 (the check judges the measure's own window, and says which clock it doubts) is the way. The kernel's lines of the failed runs are the next read.

## Another clock check on i9 (round 192, 2026-11-29)

Gate r192b, candidate 31e776fd6b on `main` aa4fc8e9b2, lane i9 (`logs/r192b/` there). "x86: network, TLS and Effector" failed in `timed_check`, after 679 s:
- the check asserts `25 000 <= guest < 26 500 and guest * 0.96 / 1000 <= slept < 33`;
- it read `guest` 25 001 ms against the host's `slept` 23.908 s, so the guest's clock ran about 4.6% fast over those seconds.

None of the candidate's requests touches the clock or `timed`. The same i9 stretch as above, now seen in a second check. The gate was stopped for another failure before its rerun, so whether it repeats is not known.

## The cause (2026-11-30)

**i9 is a WSL2 guest.** It is a Core i9-9900K under Hyper-V (`systemd-detect-virt`: `wsl`, Linux 6.6.87.2-microsoft-standard-WSL2), and `/proc/cpuinfo` lists no `vmx`. Its Linux takes its time from Hyper-V's reference page, not from the TSC (`current_clocksource`: `hyperv_clocksource_tsc_page`).

**The suites run QEMU under TCG on every lane:** `qemu_smoke.py` asks for KVM nowhere. Under TCG:
- the guest's `RDTSC` returns the host's TSC, read raw;
- the ACPI PM timer follows QEMU's virtual clock, which is the host's monotonic clock.

So the kernel's second measure compares the raw TSC with WSL2's own clock.

**On i9 that rate wandered.** The second measures of the ten runs of 2026-11-29 (`logs/check-712ba7a1-rep/i9-03` to `-12`) were 4000, 3906, 3789, 3854, 3851, 3885 and 3888 MHz among them, about 5% apart.
- In run 2 the second measure came out as high as the first (3906 against 3914), so `was / measured` failed.
- In run 3 the guest's clock ran 3.0% fast over the next 30 s, after a second measure of 3789.
- In round 192's gate (r192b), `timed_check` saw the guest's clock 4.6% fast.

On acc1 and x32 (read 2026-11-30) the host's clocksource is `tsc` itself, so the two clocks the kernel compares are one. Neither check has failed on those lanes.

**What this does not say.** Nothing here is a fault of the kernel's measure. A PC whose TSC wanders against its own PM timer would need more than two re-measures; none has been seen, and this is not evidence about one (MC-12.1).

**The mend** is on `claude/000-KRN-0296-clock-groups-off-i9`:
- `KEPT_OFF` in `scripts/land.py`;
- `tests/land_test.py`;
- section 1 of `docs/effector.md` and `docs/effector_RU.md`, i9's entry.

