# 100004-KRN-0328 — A wait or deadline sooner than the aarch64 tick ends on time, not on the next 10 ms tick

**Type:** kernel (aarch64 timer) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-09: in `main` since round 208; on the H5 the timer is timed, `wlan`'s busy turn awaited) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0022 · **Constitution:** MC-12.3, MC-12.9

## Problem

aarch64's tick is 10 ms: `TICK_MS`, 100 Hz on the EL1 virtual timer, chosen as x86's 1 ms tick cost an idle QEMU too much host time (000-KRN-0083). A wait or a receive timeout shorter than that ends on the next tick.

MOB saw it on the Orange Pi Zero Plus2 (`KRN/2026-12-03T1138Z-MOB-…`):
- `wlan`'s 1 ms wait while busy and `bcm_fmac`'s 10 ms poll both end on ticks;
- the gateway's ping over Wi-Fi is 10 to 30 ms when idle.

Not measured beyond that board (MC-12.9).

## Plan

1. **Arm the timer for the nearest deadline.** Each CPU's EL1 virtual timer is armed for the nearest deadline among the waits and timeouts of its tasks, when that is sooner than the next tick. The tick stays for accounting and the boot CPU's watchdog feed.
2. **Rejected: a shorter tick.** It is the smaller change, but it costs every CPU an interrupt more often, idle or not. Measure it against the one-shot before choosing.
3. **x86 is unchanged.** Its 1 ms tick already bounds a wait.

## Progress

**2026-12-04, on `claude/100004-KRN-0328-a-deadline-sooner-than-the-tick`:**
- **The clock.** aarch64's `interrupts::milliseconds()` reads the counter, not the ticks, as x86's does once its TSC is measured. An IPC deadline is kept in those milliseconds and could not end between two ticks before.
- **The timer.** The scheduler hands its nearest sleep's or deadline's end (`next_wake`, `next_expiry`) to `interrupts::due_at` at the end of every pass, in `wake_idle`.
  - On aarch64, when that end comes before the next tick, the boot CPU's timer is armed for it. The boot CPU ends sleeps and deadlines (`timers`), so its timer is the one armed.
  - Another CPU records the end and wakes the boot CPU (`SGI_WAKE`), which arms it in its own pass.
  - The early interrupt counts no tick: `rearm` returns none, so it is `Event::Clock`, and the tick goes on a step after the last one.
  - x86 and the browser's kernel keep their tick (`due_at` does nothing there).
- **No cost to an idle machine.** Nothing is armed sooner unless a task waits for less than a tick. `link`'s inbox, read with a 1 ms timeout before it waits up to a second on the serial port, is such a wait once a second when idle.
- **The test.** `kbench`'s `timer` group times a receive with a 1 ms timeout that nothing answers. `kbench_check` holds the median of it and of `sleep 1 ms` below 8 ms on both architectures, where aarch64's was held to no bound.
- **The kernel** is 8780 lines, its budget.
- **Built** for x86, aarch64 and the browser (wasm64) with no warning.
- **Run** in this session's container, QEMU 8.2.2, 4 vCPUs, the `bench` suite on both architectures: passed, `diag/quick.msh`'s `kbench timer ipc` now 5 rows.

  | `kbench timer` | aarch64 | x86 |
  |---|---|---|
  | sleep 1 ms (median, shortest, longest) | 1.24, 1.15, 2.00 ms | 1.98, 1.24, 2.08 ms |
  | sleep 10 ms | 10.3, 10.2, 12.0 ms | 11.0, 10.4, 11.0 ms |
  | receive, 1 ms timeout | 996 µs, 542 µs, 1.40 ms | 992 µs, 821 µs, 1.35 ms |

  QEMU's timing on one host only (MC-12.9); a receive's deadline may end up to a millisecond early, as `deadline` says.

**2026-12-04, round 207 red:** four aarch64 groups that restart the machine failed: `effector-update` ("NO RESTART SINCE IT WAS APPLIED", on acc1 and again on x32), the cable with no words, an update through the link and the updater and the modes.
- **The cause.** The counter starts with the machine, not with the kernel: QEMU's goes on through a reset, and a board's need not restart either. Uptime read from it did not fall at a restart, so the agent and the updater, which compare it with the uptime they kept, saw none.
- **The fix.** `clock::now_ns()` counts from the count at its first reading in this boot (`clock::base`), as x86's counts from its TSC base. `due_at` adds that base back to arm the timer. The kernel stays at 8780 lines.

**2026-12-04, round 208 green, in `main` 9617b5aa7:** every group of `scripts/ci_local.sh --list` passed on five Effector machines (acc1, acc2, pcu, x32, x32-2), among them the four that failed in round 207. `x86: USB image` failed once on acc1 at its "swap at once" check and passed when run again alone on x32, as in round 205; it is DRV's test and the change is aarch64's only (passed to DRV, `DRV/2026-12-04T0746Z-KRN-…`). GitHub's runners did not take the commit's jobs (queued). Open for MOB's run on the H5 (criterion 3).

**2026-12-07, MOB's run on the H5** (release 202612071704, source 541283cda: `main` 1ce4c4de3 with DRV's display loop and IR keys; four CPUs; `KRN/2026-12-07T1733Z-MOB-h5-main-timings-and-the-measurements-still-open.md`; the evidence, `docs/boards/2026-12-07-h5-timings.md` at [2463b4cd7](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2463b4cd7977cdfc3cb44c681009d4cfc9e1830e/docs/boards/2026-12-07-h5-timings.md) (not in `main` yet)):
- `kbench timer`: `sleep 1 ms` median and shortest 1.01 ms, longest 1.49 ms; `sleep 10 ms` median 10.0 ms, longest 10.1 ms; a receive with a 1 ms timeout: median 998 µs, shortest 766 µs, longest 1.22 ms. The tick no longer bounds a short wait on the board.
- **The 766 µs is within the timeout's meaning.** An IPC timeout is counted on the millisecond uptime: its deadline is the uptime's whole milliseconds at the call plus the timeout (`Scheduler::deadline`), so it ends up to a millisecond early, then the wake's delay. A sleep (`SYSCALL_WAIT`) is counted in nanoseconds and does not end early. `common/abi.rs` still said "10 ms granularity" there; it is corrected with the next ABI change.
- The gateway's ping over Wi-Fi, idle, 30 of 30: 11.9 / 26.0 / 78.5 ms (shortest / mean / longest); 5 of 5 within a download, 11.8 / 60.6 / 146 ms. It was 10 to 30 ms before (`KRN/2026-12-03T1138Z-MOB-…`). So the tick was not what kept the ping there; the radio's path is MOB's 100004-MOB-0022.
- Criterion 3 stays open: `wlan`'s busy turn has not been timed apart yet (MOB: the 60-second window mixes idle time and must not be divided into it).

## Acceptance criteria

- [x] Every QEMU group on both architectures passes (the landing gate): round 208, on 9617b5aa7.
- [x] A test shows a 1 ms receive timeout on aarch64 QEMU ending within a stated bound, not at 10 ms: `kbench_check`, its median below 8 ms (996 µs above). QEMU's own timing is the evidence there only.
- [ ] On the H5 (MOB's run): the ping and `wlan`'s busy turn timed again. Not claimed until seen.

## Related

- 000-KRN-0083: the aarch64 tick.
- 100004-KRN-0327: buffer calls on the boards.
- 100004-NET-0108: `wlan`'s asks.
