# 801-KRN-0333 — Two live workers on one CPU, so that one can wait while the other works (ABI 46)

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** [801](801-the-bench-stays-manageable.md), for EFF's 801-EFF-0039 · **Constitution:** MC-2.5, MC-12.4, MC-12.7

## Problem

EFF's request of 2026-12-08 (`requests-KRN.md`, "Effector heartbeat worker on one CPU"; `ALL/2026-12-08T0504Z-EFF-…`):

- `WORKER_START` let a program have one live worker per online CPU, indices `1..=online` (262-KRN-0163). That limit was made for parallel work, one worker per CPU.
- The Effector agent's worker that waits for `init`'s stop notice takes the only index on one CPU. Its heartbeat then needs a second worker to keep its schedule while the agent's own loop blocks in a transfer (801-EFF-0039).
- Doing the heartbeat in the notice's worker would hold the stop notice behind a blocked TLS call, and so break its two-second bound.

## Plan

1. **The limit becomes `max(online CPUs, 2)`.** On one CPU a program may have two live workers. With two CPUs or more nothing changes.
   - Every worker is still counted in its creator's task quota and charged to its memory quota.
   - It still holds exactly its granted capabilities and never a privilege.
   - Only a program started with `SPAWN_WORKERS` may start one.
   - On one CPU both go to that CPU, as the placement already falls back to it.
2. **ABI 46**, as the limit's meaning changes. `libmind` refuses a program built for 45, so the agent built for two workers never meets a kernel that allows one.
   - Changed together: `common/abi.rs`, `a64/node/src/layout.rs`'s copy, `tests/runtime.rs`, `docs/api`, `docs/profile/kernel-objects.md`, the `libmind` and `loader` comments.
3. **The timeout's text corrected in the same ABI note:** an IPC timeout is counted on the millisecond uptime and ends up to a millisecond early, not at "10 ms granularity" (100004-KRN-0328, MOB's H5 question).
4. **The QEMU `smp` suite's `workers_check`:**
   - `memtest` starts `max(cpus, 2)` workers and the next is refused;
   - on one CPU, two count on the shared page.

The heartbeat's own worker, its TLS session and its use of the second index are EFF's (801-EFF-0039). The TLS service's progress beside a stalled connect is NET's request.

## Acceptance criteria

- [ ] The kernel builds for x86 and aarch64 with no warning, within its budget (8780 lines).
- [ ] Host tests: `tests/runtime.rs` (ABI 46), `boot_abi_host`.
- [ ] The QEMU `smp` suite on one CPU and on four: two workers on one CPU, one per CPU on four, the next refused (`x86: one CPU`, `x86: AVX state, one CPU`, the 4-CPU groups).
- [ ] Every QEMU group on both architectures passes (the landing gate).

## Progress

## Related

- 262-KRN-0163: workers.
- 801-EFF-0039: the heartbeat during transfers, EFF's.
- 100004-KRN-0328: the IPC timeout's meaning.
