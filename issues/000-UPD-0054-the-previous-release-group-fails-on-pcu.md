# 000-UPD-0054 — "aarch64: an update from the previous release" fails on pcu: the updater stops after its metadata line

**Type:** the `previous` suite, `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** open (2026-11-30) · **Blocked by:** — · **Roadmap:** track A · **Constitution:** MC-12.2

## Problem

The group failed on pcu in two gates running, and passed when run again alone on x32 both times:

| Gate | pcu | The rerun on x32 |
|---|---|---|
| r194 (2026-11-30) | FAIL, 2353 s | PASS, 213 s |
| r196 (2026-11-30) | FAIL, 2359 s | PASS, 247 s |

The group passed in every gate before that, on x32 and acc1 (rounds 190 to 193 and 195), but never ran on pcu there.

**What the r196 log shows** (`logs/r196/pcu-05` on pcu):
- the old release updated itself through the link, and slot B booted on trial;
- the kernel confirmed the trial boot, and the shell prompted;
- `previous_suite` then waited for `[UPDATER] SLOT B CONFIRMED ON THE DISK` and failed without it.

**The updater's lines stop early.** Its log ends at `[UPDATER] METADATA: CHANNEL stable VERSION 6, … KEPT IN SLOT B`, and every read of it after that was empty. Neither of the lines that should come next was printed:
- `[UPDATER] STORE: …`, which comes once `Store::open` answers;
- `[UPDATER] TRIAL BOOT: CONFIRMED ON THE DISK ONLY ONCE INIT CONFIRMS IT`.

So the updater was still inside `raise_floor`, `drop_bundle` or `Store::open` (the block store) when the check stopped reading.

**Not known yet:**
- whether it was waiting on the block store, which mounts after `keystore` gives it a device key;
- or whether it was blocked for good;
- why only pcu shows it: it has 4 cores, the fewest of the lanes, and the group ran nearly 40 minutes there, most of it before the trial boot.

## Plan

1. Run the group alone on pcu, and keep the whole QEMU log with every service's lines (`dmesg`, `logs` of `updater` and `blockstore`) at the point where the check gives up.
2. Name what the updater waits for. If it is waiting, make the check wait on that event with a deadline instead of a count of reads. If it is blocked, fix the updater.
3. Run the group three times on pcu.

## Acceptance criteria

- [ ] The cause is named from a pcu run.
- [ ] The fix is made in the updater, or in the check's wait with the reason.
- [ ] The group passes three times running on pcu.

## Related

- 351-UPD-0033: the updater keeps its releases in the block store (`Store::open`).
- 801-UPD-0045 and 0046: a trial and what ends it.
