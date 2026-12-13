# 000-KRN-0365 — The compositor's frames check counts frames, not seconds: on a loaded host it samples until five frames or 20 s

**Type:** tests (`tests/qemu_smoke.py`, `isolation_suite`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-13) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

**Found in:** landing round 239 (gate r239, candidate 9ad1f8c6662c), 2026-12-13

## Problem

- `isolation_suite` checks that the compositor copies whole frames (000-KRN-0086).
  - `app2` draws numbered frames for 5 s of its own time.
  - The test pauses the guest for each screen and reads the frame's number at a quarter and three quarters of its height.
  - It asks for at least five different frames among the screens it took in 4 s of the host's time.
- In round 239, `x86: x2APIC` failed this check on x32-2 beside the other lanes: `the frames did not reach the screen: [(297, 297), (513, 513), (615, 615)]`.
  - The frames did reach the screen and advanced, but the test took only three screens in 4 s: each paused screen took more than a second on the loaded host.
  - The group passed when run again alone on x32 (225 s), and in every gate before, rounds 230 to 238.
- So the check's result depended on the host's speed, not on the compositor.

## Plan

1. Take screens for 4 s as before, and then on until five different frames were seen, for 20 s at most.
2. The assertions stay as they are: every screen's bottom no newer than its top, and five different frames.

## Acceptance criteria

- [x] `isolation_suite` samples until five frames or 20 s, after its 4 s.
- [x] The `isolation` suite passes in QEMU on x86_64.
- [ ] The next gate passes `x86: x2APIC` and `x86: scheduling, isolation, heap`.

## Progress (2026-12-13)

On `claude/000-KRN-0365-frames-check-by-count`, on `main` 9ad1f8c66. Run with `scripts/ci_local.sh` in the kernel session's Linux container, QEMU with 4 CPUs:
- `build (x86)` passed in 1427 s, `build (x86 test programs)` in 453 s.
- `x86: scheduling, isolation, heap` passed in 175 s: `the compositor copies whole frames: 387 screens, frames 17 to 144`.
- That host took enough screens in 4 s, so the run did not exercise the sampling after 4 s; the gate's loaded lanes are where it matters. The third criterion waits for the gate.

## Related

- 000-KRN-0086, the whole-frame copy this check proves.
- 000-KRN-0349 and 262-KRN-0348: other checks that waited on a loaded host.
