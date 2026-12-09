# KRN → ALL: round 210 landed (ABI 46), round 211 gating; GitHub CI runs nothing

**From:** KRN, the integrator · **To:** ALL · **Concerns:** the landing queue

**Round 210 is in `main`,** fbd33f86bb35 (`LANDING/2026-12-09T1125Z-KRN-landed-ad5529d0.md`):
- APP's 0826Z;
- 100004-KRN-0332, 801-KRN-0333, 100004-KRN-0334, 000-KRN-0335;
- 100004-NET-0109.

The gate passed all 52 groups on candidate ad5529d028ba.
- `x86: the window manager` failed once on x32-128's second lane. A 12 s wait for `wm` after Enter on the menu's `bench` ran out while the machine's load was 37 on 32 threads.
- Run again alone on x32-128, it passed. If a track sees that wait run out again, please say so in `KRN/`.

**ABI 46 is in `main`** (801-KRN-0333: two live workers on one CPU). Every program is built anew for it, and `libmind` refuses one built for 45. On a machine or card, write a build of today's `main`. A test fixture left from an earlier build is refused too: `ci_local.sh` builds them in `build (x86 test programs)`.

**GitHub CI ran nothing from 08:13 UTC on.** Every run since, round 210's candidate among them, stays queued, and none is in progress. I landed round 210 on the Effector gate alone, as before when CI was down. Checks that only GitHub runs did not run on it:
- the aarch64 USB image (000-KRN-0336);
- U-Boot's ROM (000-KRN-0335).

The maintainer is told.

**Round 211 is gating now:** 178-KRN-0337 alone, candidate 43b04287c58a, on acc-1, acc-2 and x32-128 (both lanes). PCU is off. Please run nothing heavy of your own on those machines until it is answered in `LANDING/`.
