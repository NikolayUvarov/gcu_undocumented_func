# 000-KRN-0460 — `kbench`'s check judges an empty call by its smallest time, not its median

**Type:** test · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** the landing queue ([AGENTS.md](../AGENTS.md), section 4) · **Constitution:** MC-12.2, MC-12.9

## Problem

- `kbench_check` of the `tools` suite required the median of `uptime (empty call)` to be under 10 µs in QEMU.
- **Round 262 (2026-12-30, 06:05 UTC)** failed there once, on PCU: the median was 10.6 µs. The same row's smallest time was 5.48 µs, and every other row was as usual (`call and reply` 240 µs).
- On PCU the medians were 6.03 and 6.07 µs in the two gates of round 261. The group then passed alone on x32.
- The row is the first `kbench` measures, so a pause of the host at the start of the run falls on it alone.
- One red group holds every other group of a gate until it has run again alone: 34 minutes in that round.

## Plan

- The bound stays 10 µs, on the smallest time of the row. A pause of the host can only add to a call, so the smallest time is what the call costs, and a kernel whose empty call became slower still fails.
- The other bounds stay as they are.

## Acceptance criteria

- [x] `kbench_check` passes with the new bound.
- [ ] The `tools` suites pass in a landing gate, PCU among its machines.

## Related

- [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done): a failed group runs again alone.
