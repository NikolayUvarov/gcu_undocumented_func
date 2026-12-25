# 000-KRN-0428 — An endpoint's quota comes back when its last capability goes, not at the reaper's next pass

**Type:** kernel · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-1.7, MC-5.1, MC-12.3

**Found by:** KRN's review of AGT's 262-KRN-0178 (`agy/262-KRN-0178-shell-badge-and-nnd-scopes`, 050786ab93). `nnd` runs with `quota_endpoints = 1`. To work around the kernel, it retries `ENDPOINT_CREATE` 50 times, 10 ms apart (`new_notices`), after it drops the endpoint it used for a worker's notices.

## Problem

- `used_endpoints` counts an endpoint against its creator while `endpoints[e]` is set (`kernel/src/scheduler.rs`).
- Only the reaper clears that mark, when it sweeps the endpoints nobody holds (`reap`, the `used` table). `ipc::drop_cap` of the last capability does not clear it.
- The reaper runs in CPU 0's idle pass: at once after a task ends, else at most every `REAP_MS` (10 ms). It does not run at all while CPU 0 has no idle pass.
- So a task that drops its only endpoint and creates another gets `ERR_LIMIT` for a while. How long depends on CPU 0's load, not on the task: 500 ms of retries can fail on a busy machine.
- Beside it: `SYSCALL_ENDPOINT_CREATE` calls `new_endpoint()` before the quota check, so a refused create may still double the endpoint tables.

## Plan

1. When `ENDPOINT_CREATE` finds the quota spent, sweep once under the lock and check again before `ERR_LIMIT`:
   - the sweep finds the endpoints no capability, pending capability or IRQ binding holds;
   - it is the reaper's `used` scan, moved into a function both call;
   - it costs one scan of the capability spaces, and only on a create the quota would refuse.
2. The quota check comes before `new_endpoint()`, so a refused create grows nothing.
3. After it lands, `nnd`'s retry loop can go. That is APP's choice, and a note in 262-KRN-0178's follow-up.

## Acceptance criteria

1. A kernel check, x86 and aarch64, with one CPU kept busy:
   - a task with `quota_endpoints = 1` creates, drops and creates an endpoint 1000 times;
   - every create succeeds at once, with CPU 0 kept from idling.
2. A refused create (a second endpoint while the first is held) leaves the endpoint tables' length unchanged (`stat`).
3. The kernel budget (`scripts/kernel_budget.py`) is updated in the same commit if it grows.

## Progress

**2026-12-24, on `claude/000-KRN-0443-waits-end-with-their-capability`:**

- **The change.** `ENDPOINT_CREATE` and `SPAWN` ask `endpoints_over`: a request over the quota sweeps the endpoints once and is refused only if it still is over. The sweep is the reaper's own scan in a function of its own (`sweep_endpoints`), marking the table in place. The quota is asked before the tables grow, so a refused create grows nothing; that is read from the code, no check shows it.
- **The check.** `memtest recreate 1000` in the `busy` suite, with `app2` spinning on every CPU: it fills its quota of 4, then drops and creates an endpoint 1000 times and expects no refusal. It passes on x86-64 with 4 CPUs (x32-128, 17 µs a create on average) and on aarch64 with 1, 2 and 4 CPUs; on the kernel of `main` before it, all 1000 creates were refused (aarch64, 4 CPUs). QEMU's figures, not a machine's.

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). The `busy` suite with the check of 1000 endpoints passed there on x86-64. **Left:** the second criterion.

## Related

- 262-KRN-0178 (AGT's closing branch): `nnd`'s `new_notices`.
- 100004-KRN-0327: the reaper's cadence (`REAP_SOON`, `REAP_MS`).
- Issue 171: endpoint tables that grow and shrink.
