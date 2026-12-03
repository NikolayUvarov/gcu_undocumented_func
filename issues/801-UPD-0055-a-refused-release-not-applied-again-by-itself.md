# 801-UPD-0055 — A release a trial refused is not applied again by itself at each boot of the slot before

**Type:** updater · **Owner:** `UPD` (the kernel session) · **Priority:** P2 · **Status:** in progress (2026-12-03: in `main` since round 202, 0a15309711ae; MOB's run on the board waits) · **Blocked by:** — · **Main task:** [801](801-the-bench-stays-manageable.md) · **Constitution:** MC-9.2, MC-9.4

## Problem

MOB's report from the Orange Pi Zero Plus2 (`KRN/2026-12-02T2351Z-MOB-the-cables-refused-release-is-applied-again-at-each-boot-of-the-slot-before.md`):
- A release put in `data/link/rel/` was refused on trial (`NO HEARTBEAT ACCEPTED IN 600 S: no-network`), and the board fell back to slot A.
- Within about 40 s, slot A's updater applied the same release again, and the board went back into B on trial. It alternated so from 22:41 UTC.
- **The cause:** `cable()` remembers the cable's timestamp in memory only, so each boot takes it as new. Neither `cable()` nor `automatic()` reads `system/updater/refused`.

A machine whose trial fails for any reason would loop the same way, over the cable or over the network with `automatic apply`.

## Plan

1. A check by itself, automatic or the cable's, finds the version that `system/updater/refused` names (801-UPD-0037): it does not stage or apply it. A newer release is taken. `update apply`, asked by a person, still applies it.
2. The line is said once. The refusal stays the update state's failure, though the check cleared it.
3. A QEMU check: release 6 in `data/link/rel/`, with `system/updater/refused` naming version 6.

## Acceptance criteria

- [x] The updater builds for x86 and aarch64 with no warning.
- [x] `refused_cable_check` in the `cable` suite passes on x86 and aarch64 (round 202's gate, green on 0a15309711ae). It checks that the refusal is said once, that nothing is fetched, applied or written as a record in three looks, that the refusal is kept, and that `update status` names it.
- [x] The suites `cable`, `linkupdate`, `updater` and `rollback` pass (round 202's gate, both architectures). They are this change's neighbours.
- [ ] On the Zero Plus2: after a refused trial, slot A stays (MOB's run). Not claimed until seen.

## Progress

2026-12-03, on `claude/801-UPD-0055-a-refused-release-not-applied-again`:
- `refused_version()` reads `system/updater/refused`'s first line. `Updater::refused_again` is checked after `check()` in `automatic()` and `cable()`.
- The cable's look then ends as a refused one: `cable_seen` is kept, so the next looks cost nothing until the timestamp changes.
- `tests/qemu_smoke.py`'s `refused_cable_check` was added to the `cable` suite.
- **Run here, x86 QEMU, `--suites cable`:** `cable_without_words_check` and `refused_cable_check` passed. The refusal was said once; in three looks nothing was fetched, applied or written as a boot record; `update status` named it.

## Related

- 801-UPD-0037: a refused trial's reason kept. 801-UPD-0039: the cable's directory always read.
- MOB's 100004-MOB-0015: the board on which it was seen.
