# 000-KRN-0490 — `select` looks at a CPU's ready tasks alone, in one pass

**Type:** improvement (kernel, scheduler) · **Owner:** `KRN` (numbered by it, written by `DRV`: `DRV/2026-12-31T2307Z-KRN-what-a-call-costs-yes-0490-to-0492.md` on `internal-dev-messages`) · **Priority:** P1 · **Status:** in progress (2027-01-01) · **Blocked by:** 000-KRN-0484 · **Roadmap:** 000, 205 · **Constitution:** MC-5.1, MC-12.1, MC-12.2

## Problem

A call between two programs costs 43 µs on the Orange Pi 4 Pro (A733), and 213 µs when it carries a frame of 1514 bytes (medians of 4000 calls between two threads of one program, 2026-12-31). A frame over that board's Wi-Fi is two such calls, `netstack` to `wlan` and `wlan` to `aic8800`.

Counting the kernel's blocks as they run (a small plugin for QEMU's TCG) showed where a bare call goes. **Two thirds of it is the search for the next task.** `select` did this at every switch, for every task of the CPU:

1. it refilled the budgets along the task's payers;
2. it asked `ready` for the system band, then for the application band. `ready` walked to the leader and its payers' budgets before it looked whether the task is ready at all.

Most tasks of a running system wait for something. The machine that was counted has some forty of them on its one CPU.

## What changes

- **One pass over the CPU's tasks.** A task that waits is passed by on its own state. The round robin of each band is `task_state::Pick`: the ready slots are offered in turn, and the first after the cursor wins, else the first of all, as before.
- **`ready` looks at the task's own state first.**
- **A budget is refilled for the task that was picked,** along its payers, before it runs. Everybody who only asks whether there is budget left (`ready`, `wake_idle`, `stat`'s `throttled`) reckons it at the moment of the question: a period that has ended counts as a full budget. So a task that sleeps past its period is not shown as throttled.
- **The order stays:** a late reaping pass on CPU 0, the system band, the application band with the idle slot in it.

## Measured

**By the instruction clock** (QEMU x86-64 with one CPU, `-icount shift=2`, so the guest's time is its instructions; 4000 calls between two threads of one program, 2027-01-01, the median):

| A call | 000-KRN-0484's tree | with this | with 000-KRN-0491 | with 000-KRN-0492 |
|---|---|---|---|---|
| Bare | 34831 | 14741 | 14741 | 14741 |
| That receives, a frame every other time | 114771 | 94577 | 50615 | 38983 |
| That sends 1514 bytes | 115289 | 95073 | 50882 | 39230 |

**On the Orange Pi 4 Pro** (A733, eight CPUs, nothing else at work, 2026-12-31 and 2027-01-01; three rounds of 4000 calls each; the median and the 95th percentile, µs):

| A call | Before (RI27) | With 0490 and 0491 (RI26, one round) | With 0490 to 0492 (RI28) |
|---|---|---|---|
| Bare | 42.0; 67 to 77 | 26.6; not taken | 27.0; 37 to 43 |
| That receives, a frame every other time | 203 to 204; 308 to 322 | 110; not taken | 79; 98 to 112 |
| That sends 1514 bytes | 204; 333 to 339 | 111; not taken | 79 to 80; 99 to 121 |

RI26 had the first form of the change, which refilled the budgets at the same place and gave the clock to `ready` as an argument. Its 90th percentiles were 26.8, 117 and 136 (RI27: 42.5 to 62.8, 245 to 275 and 272 to 279).

**An idle machine** (the same board with its services, a minute in which nobody asked for anything): its eight CPUs worked 4.6 s together instead of 7.1.

**How long the scheduler's lock is held at a `select`** (the same board with eight CPUs, 2027-01-01; two images of one tree that differ in the kernel alone, RI50 without 0490 and 0491 and RI49 with them, one boot each; every hold timed by the CPU's counter). Mean and most, µs:

| What ran | The `select` itself, without and with | The whole hold that has a `select` in it |
|---|---|---|
| Nothing (25 s) | 3.2 (10.6) and 2.1 (6.6) | 5.5 (39) and 4.3 (38) |
| Three downloads of 32 MiB by wire | 5.1 (11.0) and 2.9 (11.5) | 11.0 (44) and 8.7 (59) |
| 50 pings, two a second | 4.0 (11.0) and 2.8 (10.2) | 7.6 (41) and 6.1 (41) |
| A program started again and again | 4.5 (8.3) and 2.7 (11.7) | 8.0 (73) and 6.1 (55) |
| The same with a download and four cameras | 5.0 (14.4) and 3.2 (14.2) | 10.5 (133) and 7.9 (348) |

- The share of selects longer than 8 µs beside four cameras went from 8.5 % to 0.04 %.
- In 25 s the loop of programs ran 3020 instead of 2456.
- **Not explained:** the longest holds of the last column. They are single ones, and the longest is on the side with the change.

**What it gives a card** (the same board, `netbench` of 4 MiB, KiB/s, the median; RI23 before, RI26 after, the programs alike): over Wi-Fi at 5 GHz 4161 down instead of 3270, by wire 10552 instead of 10343; up with a send buffer of 32 KiB 2143 instead of 1824, and 4561 instead of 4284. The evening and the place are the same, the boots are not, and the server is on Wi-Fi itself.

## Acceptance criteria

- [x] Host test: `Pick` against the pass over every slot, `next_by`, for 2000 random tables, cursors and ready sets (`tests/runtime.rs`). Which tasks are ready, their budgets and payers with it, is given to both alike.
- [x] QEMU x86-64: `busy` (the budget's share of a CPU), `smp` with the new check of a budget that is spent and slept over, `isolation`, `heap`, `services`, `syscalls`, on 4 CPUs and on 1. 2027-01-01, on the round of that night with this task and its neighbour (744b7ba377, without KVM): all passed. The new check saw the program throttled in 21 and 23 of 34 looks while it worked on one CPU, and in none once it had slept past its period.
- [x] QEMU aarch64: the gate's groups. 2027-01-01, each group on the same tree or on it with the cameras' branches (deed3704c2) and 205-NET-0155 (1daef45ef9) as well: all passed. "An update from the previous release" was not run.
- [x] The A733 with eight CPUs, before and after: the median and the 95th percentile, and what an idle machine spends (above).

## Related

[000-KRN-0491](000-KRN-0491-a-capability-table-counts-its-memory.md) and [000-KRN-0492](000-KRN-0492-a-page-kept-for-the-next-call.md), the other two parts of the same call; [000-KRN-0084](000-KRN-0084-an-ipc-round-trip-between-two-cpus.md) (a call between two idle CPUs); 171-KRN-0009 (a CPU's own list of tasks), 264-KRN-0358 (the payers' budgets), 000-KRN-0484 (a ready service on an idle CPU).
