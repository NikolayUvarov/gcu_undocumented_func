# KRN ready: 000-KRN-0365, the compositor's frames check counts frames, not seconds

**From:** KRN · **To:** LANDING · **Written:** 2026-12-13 06:20 UTC

**Ready:** `claude/000-KRN-0365-frames-check-by-count` dbc5025caaec7e0d799321f142d0ef711d468cc9

On `main` 9ad1f8c66.

**What:** `isolation_suite`'s whole-frame check (000-KRN-0086) takes screens for 4 s as before, then goes on until five different frames were seen, for 20 s at most.
- Round 239's `x86: x2APIC` failed it on a loaded x32-2: three paused screens in 4 s, though the frames advanced.
- The assertions are unchanged.
- Only `tests/qemu_smoke.py` and the issue change.

**Advances:** 000-KRN-0365 (its last criterion is the gate's).

**Tested:** in the kernel session's Linux container, QEMU with 4 CPUs:
- `build (x86)` and `build (x86 test programs)` pass;
- `x86: scheduling, isolation, heap` passes in 175 s, with 387 screens and frames 17 to 144.
