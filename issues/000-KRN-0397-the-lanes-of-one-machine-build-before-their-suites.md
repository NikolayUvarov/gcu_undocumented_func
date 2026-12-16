# 000-KRN-0397 — The lanes of one gate machine build their images before either runs a suite

**Type:** the landing gate (`scripts/land.py`, `tests/land_test.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

"x86: boot, display, shell, memory, clock" failed on x32-2 in two gates of round 243 in a row. It passed in r243c, where both lanes' builds came from their caches in a few seconds.

| Gate | Where it failed on x32-2 | x32, the other lane on the same machine |
|---|---|---|
| r243d (2026-12-16) | 08:56:27: the trial check's second boot had no "THE LAST RUN DID NOT END AS ASKED" line | "build (aarch64)", 08:53:21–08:57:37 |
| r243e (2026-12-16) | 11:47:26: `blocks -d 3 pattern 5000` in the store disk check ran past the 8 s wait | "build (aarch64)", 11:45:39–11:49:53 |

r243e's stuck record (`mind-core-stuck-548659-1.log`, from 000-KRN-0234) shows the following:

- **The tasks.** The shell waits on the loader, the loader on `vfs_server`, and `vfs_server` on `ata`. The CPUs are halted.
- **The IDE disk.** It took 102 reads in that second, with 221 ms of QEMU's device time between them: about 2.2 ms a read.
- **Why that is slow.** `ata` polls without interrupts. It spins 2 ms (`SPIN_NS`), then sleeps a tick (`ata/src/ide.rs`). So each read just past 2 ms costs a whole tick, and the program loads at about 100 reads a second.

The build runs under `nice -n 10` (000-KRN-0349), but that lowers only its CPU priority, not its IO. Round 222's stall had the same neighbour: "build (aarch64)" under `nice` on the other lane (000-KRN-0349's table).

**Why the build lands beside a suite.** A pool lane builds an image the first time it takes one of that image's groups. x32 takes "host tests" first (about 50 min). Its first aarch64 group therefore comes, with the aarch64 build, while x32-2 is deep in its own suites.

## Plan

In `Gate.pool`, a machine with more than one lane builds first:
- each of its lanes builds every image it may read (`POOL_PARTS` of the machine, against the parts in the queue) before it takes a group;
- no lane of that machine starts a suite until the others have built too, or `BUILDS_WAIT` (1 h) has passed;
- a lane whose tree failed lets the others go on at once.

A machine with one lane keeps building an image only when it takes one of its groups. The plan's estimate (`simulate`) counts the same builds.

## Acceptance criteria

1. `tests/land_test.py` passes, with a test that two lanes of one machine build both images first and run no suite before the last build there ends, and that a single-lane machine builds only what its groups read.
2. The next pool gate's log on x32 and x32-2 shows each lane's builds before any suite on that machine.
3. "x86: boot, display, shell, memory, clock" passes in the pool gates that follow, on whichever lane takes it, with no build beside it on its machine.

## Not changed

- **"host tests" still runs at full priority beside the other lane's suites.** It passed in every round so far.
- **The 8 s wait and `ata`'s 2 ms spin.** The driver is DRV's (`ata/`). A read just past the spin costing a whole tick is a remark for DRV, not part of this task.
- **These are QEMU's figures on x32** (MC-12.1, 12.2). They say what a build did to the other lane, not anything of the kernel or of `ata` on hardware.

## Related

- [000-KRN-0349](../issues-done/000-KRN-0349-a-programs-start-beside-another-gate-lane.done): the same stall beside the reproducible and previous-release builds, which then moved under `nice`.
- [262-KRN-0348](../issues-done/262-KRN-0348-tasks-leave-a-cpu-that-zeroes.done): a stall with another cause.

## Progress (2026-12-16, KRN)

- In main since round 243 (91e1d56e1; gate r243f on candidate 70e9be57ac32, every group of `scripts/ci_local.sh --list` green on acc1, acc2, x32 and x32-2, no rerun).
- **Criterion 1: met.** `tests/land_test.py` passed with the new test on the branch, and again in the gate's host tests.
- **Criterion 2: met in r243f.**
  - x32 and x32-2 built x86 at 12:30, the test programs at 12:31 and aarch64 at 12:37 to 12:38, before any suite.
  - No suite failed on either lane.
- **Criterion 3: one gate so far.** "x86: boot, display, shell, memory, clock" passed on acc1 in r243f. It stays open for the gates that follow.
- **The findings** are in [knowledge/10](../knowledge/10-gate-suites-beside-builds.md).
