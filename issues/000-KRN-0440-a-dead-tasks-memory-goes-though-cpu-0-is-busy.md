# 000-KRN-0440 — A dead task's memory is revoked and freed within a bound, though CPU 0 is never idle

**Type:** kernel · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-3.5, MC-3.6, MC-3.13, MC-6.5

**Found by:** APP's question of 2026-12-24 (`KRN/2026-12-24T1138Z-APP-a-lease-gone-shortly-after-peer.md` on `internal-dev-messages`), for 205-APP-0195's `lend_check`

## Problem

Read in the code of `main` 13f6ae31f, and measured in QEMU (below):

- **Two moments.** `terminate` marks a task `Exited` and answers its callers with `Peer` at once. What the task lent is revoked later, in `reap` (`revoke_lent`, 205-KRN-0396). Its frames, screen and image go there too.
- **Who reaps.** On x86-64 and aarch64 only CPU 0's idle loop calls `reap` (`kernel/src/main.rs`). `select` takes the idle loop only when CPU 0 has no ready task.
- **So there is no bound.** While a program keeps CPU 0 busy, a dead task's leases stay: a borrower goes on reading the dead owner's bytes, and the frames do not return to the pool. With one CPU, any program that never waits is enough. [000-KRN-0428](../issues-done/000-KRN-0428-an-endpoints-quota-back-when-its-last-capability-goes.done) met the same gap for an endpoint's quota.
- **What was seen.** APP: one run of the `shell` suite (x86-64, QEMU without KVM, 4 CPUs) in which the borrower had its `Peer` and still held the lease; the next run had 0 ms between the two.

`docs/api` promised the revocation and said nothing of its moment. It says now that it comes after the end is told, with no bound yet.

## Plan

1. **Measure first.** QEMU, 1 and 4 CPUs: a program that never waits on CPU 0, then a task with a lease killed. Does the lease go, and when? The same for `FRAMES_FREE`.
2. **A bound.** When something waits to be reaped for longer than a set time, the CPU that notices it in its tick or `select` reaps, whether idle or not. The pass stays short, or goes in steps, as it holds the scheduler's lock (100004-KRN-0327, 000-KRN-0434).
3. **Decide the order.** Either the caller learns of the end only after the revocation, or the documented rule stays "within the bound after". The first makes every kill wait for a pass over all tasks; the second needs no more than step 2.
4. **`docs/api` and the profile** state the bound that was measured.

## Acceptance criteria

- [x] QEMU on 1 and 4 CPUs, both architectures: with CPU 0 kept busy by a program, a killed owner's lease is gone from its borrower and its frames are back in the pool within the stated time.
- [x] The longest hold of the scheduler's lock by the pass is measured, and is no longer than today's.
- [x] `docs/api` names the bound and the order.

## Progress

**2026-12-24, on `claude/000-KRN-0443-waits-end-with-their-capability`, with 000-KRN-0428 and 000-KRN-0443:**

- **Measured before the change** (QEMU without KVM, x86-64, 1 and 4 CPUs, `app2` spinning on each CPU): 20 s after a program was killed, its 4.3 MB were not back in the pool.
- **The change.** `select` gives CPU 0 to the idle loop, which reaps, when the last pass is 50 ms or more old (`REAP_LATE_MS`), though a task is ready there. The pass itself is the one of before, so its hold of the scheduler's lock is today's; it runs beside ready tasks now, at most once in 50 ms.
- **After it:** the memory is back in 0.1 s.
- **The order stays** (step 3): the end is told first, the revocation follows within the bound.
- **A test:** `busy_suite` kills a program while `app2` spins on every CPU and expects its memory back within 5 s. It passes with the change on x86-64 (4 CPUs) and aarch64 (1 and 4 CPUs), and fails without it.

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). **Left:** the lease of a killed owner under a busy CPU 0 on aarch64, and the hold of the scheduler's lock by the pass.

**2026-12-25, on `claude/000-KRN-0440-a-lease-under-a-busy-cpu-0`:** the kernel is unchanged; the `busy` suite runs the lease check of the `shell` suite (`lend_check`) too, while `app2` spins on every CPU.

- **The lease of a killed owner,** ms from the moment its borrower was told of the end until its slot was empty (QEMU, TCG):

  | Configuration | Where | ms |
  |---|---|---|
  | x86-64, 4 CPUs, three runs, two with the probe below | this session's container | 0, 0, 0 |
  | x86-64, 1 CPU, two runs, one with the probe | the same | 1, 4 |
  | x86-64, 1 CPU, `-cpu max` | the same | 36 |
  | aarch64, 4 CPUs, two runs | acc1 | 0, 1 |
  | aarch64, 1 CPU, two runs | acc1 | 0, 0 |

  The bound says 50 ms and the tick after it. The frames' check of 2026-12-24 passed in the same runs.
- **The check sees the fault:** with `reap_late` answering false, the kernel fails it on 1 and on 4 CPUs: the slot is still held after 5 s.
- **How long the pass holds the lock,** by a probe around `reap` (x86-64, the same container, not in the repository): the same program started and killed 20 times with CPU 0 idle, as before the change, and 20 times with `app2` on every CPU.

  | CPUs | CPU 0 | Average | Longest |
  |---|---|---|---|
  | 4 | idle | 429 µs | 2361 µs |
  | 4 | busy | 379 µs | 477 µs |
  | 1 | idle | 366 µs | 2204 µs |
  | 1 | busy | 285 µs | 410 µs |

  A pass with no dead task took 124 and 141 µs on average with nothing ready on CPU 0, 132 and 174 µs with a task ready there. The longest were 358 and 923 µs, and 1144 and 1231 µs; these two came before `app2` ran, while the programs started. The pass is the same function in every case, so what differs is the host's own work in between: read the averages. A board's figures are not measured.

## Related

[205-KRN-0396](../issues-done/205-KRN-0396-memory-lent-by-a-task-that-dies.done) (the rule), [000-KRN-0428](../issues-done/000-KRN-0428-an-endpoints-quota-back-when-its-last-capability-goes.done), [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md).
