# 100004-NET-0104 — `timed` sets a clock that reads none, counting from the floor as a first set

**Type:** `timed` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 197; MOB's board run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's [100004-MOB-0016](100004-MOB-0016-the-boards-clock-so-their-updates-apply.md) · **Constitution:** MC-11.4, MC-12.3

## Problem

MOB, `ALL/2026-11-30T0850Z-MOB-…`. A board with no battery-backed clock reads none until something sets it: `rtc`'s clock in memory, or an Allwinner RTC with no time since power came. `timed` read the clock before it asked the servers. When it read none, each round logged `THE CLOCK CANNOT BE READ` and returned, so `timed` never set the clock. TLS then fails with `FailedToGetCurrentTime`, and the boards stay off Effector.

## Plan

- **The rule:** when the clock reads none, the round counts from the floor (the build's commit time, or the latest time set) and is a first set. This is `mind::sntp::start`, host-tested.
- **What stays the same:**
  - two servers must still agree within a second;
  - nothing before the floor is set;
  - a step beyond 24 hours is taken because it is a first set.
- **The lines:**
  - `[TIMED] THE CLOCK READS NONE: THIS ROUND COUNTS FROM THE FLOOR … AS A FIRST SET`;
  - after a set, `[TIMED] SET … (THE CLOCK READ NONE), n OF m SERVERS AGREED`.

**Not in this task:** NTS-KE checks the server's certificate dates over TLS, and needs the time for that. So on such a board NTS cannot give the first time. The plain servers in the board's policy give it, as MOB's `netpolicy.txt` lines have it. Checking the certificate without its dates at the first set, as chrony's `nocerttimecheck` does, is a later task. That cost is recorded in MOB's issue and the boards' threat models.

## Acceptance criteria

- [x] Host test (`tests/sntp_host.rs`):
  - a clock that reads none gives the floor and a first set;
  - from there a step of a year is taken;
  - a time before the floor is not;
  - without the first set, the same step is not.
- [x] The `timed` checks in the network groups pass. With a clock that reads a time, nothing changes.
- [ ] On a board without a set clock, `timed` sets it from two plain servers that agree, and TLS then works (MOB's run). Not claimed until seen.

QEMU shows no criterion 3: its only machine whose clock reads none is aarch64 without ACPI, and the network groups do not run it.

## Progress

- **2026-11-30, round 197** (`main` 7eb0fa2c2c, gate r197c green in all 64 groups):
  - `tests/sntp_host.rs` passed, 12 of 12, with the new case for a clock that reads none;
  - the network groups' `timed` checks passed on x86 and aarch64, on clocks that read a time;
  - the board run is MOB's (criterion 3).

## Related

- 100004-MOB-0016: the boards' clock.
- 100004-KRN-0312: `init` starts `rtc` with a clock in memory where there is no RTC.
- 111-NET-0057: `timed` within bounds.
