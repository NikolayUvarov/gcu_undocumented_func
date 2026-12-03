# 000-KRN-0326 — The x86 watchdog and panic test kernels stop at 20 s of uptime, not 20 s of ticks

**Type:** kernel (test kernels) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-03: made on its branch) · **Blocked by:** — · **Main task:** none; for [000-KRN-0076](000-KRN-0076-a-frozen-machine-restarts-and-starts-safely.md)'s suite · **Constitution:** MC-12.2, MC-12.9

## Problem

The landing gate of round 202 (candidate 0a15309711ae, 2026-12-03) failed the group `x86: the watchdog` once, on x32. The same group passed when it ran again alone, so the gate was green and the round landed.

- **What failed.** The second boot's `init` said `THE LAST RUN DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER), EVERY START OF THE SAFE START'S LIST SETTLED: A NORMAL START`. The suite expects `SAFE START: … THE WATCHDOG RESTARTED IT; NOT STARTED: …`.
- **What that means.** When the `watchdog-test` kernel stopped every CPU, the run's mark named no start of the safe start's list. A start leaves the mark only once it has settled, `SETTLE_MS` (30 s) past both itself and READY (`init/src/safe.rs`).
- **Why it can happen.** On x86 the test kernels count their 20 s in `advance()` by `TICKS`, one per 1 ms tick taken. Uptime, which `init` counts in, comes from the TSC once it is calibrated. Its comment says why: a tick the CPU took late is not lost to it. On a busy host under TCG, ticks are dropped. The tick count's 20 s can then fall more than 30 s past READY in uptime, after every start settled.
- **What is not shown.** The gate kept the assertion, not the first boot's console. The log does not show which of two causes it was: the dropped ticks, or a first boot so slow that no start of the list had begun by the stop. Its 99 s to the failure does not settle it (MC-12.2).
- **Either way, the two clocks disagree.** The test kernel's stop is not on the clock that `init`'s decisions are made on.
- **The panic test.** The `panic-test` kernel's second panic, "while the safe start's list is starting" (801-KRN-0261), is counted the same way.
- **aarch64 is not affected.** Its `advance(ticks)` adds every tick that passed, and its uptime is that count.

## Plan

1. In `kernel/src/arch/x86_64/interrupts.rs`, the `watchdog-test` and `watchdog-late-test` stop is taken at the first second's tick when `milliseconds()` (uptime) has reached 20 000, instead of when the tick count reaches 20 s.
2. The `panic-test` kernel's second panic is changed the same way.
3. The stop and the panic are final, so `>=` takes them once.
4. The normal kernel is unchanged: both lines exist only in the test kernels' features.

## Acceptance criteria

- [ ] The x86 kernel and the `watchdog-test`, `watchdog-late-test` and `panic-test` kernels build with no warning.
- [ ] The x86 groups that boot these kernels pass:
  - `x86: the watchdog`;
  - `x86: boot, display, shell, memory, clock`, whose boot suite runs the panic kernel;
  - `x86: a release that loses the server, rolled back`, whose rollback suite runs a release with the panic kernel.
- [ ] The landing gate runs every group.

## Related

- [000-KRN-0076](000-KRN-0076-a-frozen-machine-restarts-and-starts-safely.md): the watchdog and the safe start.
- 000-KRN-0217 and [000-KRN-0241](../issues-done/000-KRN-0241-the-safe-start-notice-read-across-a-kernel-line.done): the safe start's list, and an earlier fix to this suite on x32.
- 801-KRN-0261: the panic test's second panic.
- Round 202's answer in `LANDING/` on `internal-dev-messages`.
