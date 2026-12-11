# 000-KRN-0349 — A program's start from the x86 suites' IDE disk took more than 8 s beside another gate lane

**Type:** tests, the landing gate (`tests/qemu_smoke.py`, `scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

Two x86 groups failed on x32 because a command's 8 s wait for the shell's prompt ran out. Both passed when run again alone.

| Round | Group | What ran out | The other lane on x32 then |
|---|---|---|---|
| 221 (2026-12-11) | "x86: x2APIC" (x32) | the normal suite's 31st `run memtest hold 0 &` of 40 | x32-2 began "x86: an update from the previous release" 01:07:53, which builds the previous `main` first (`scripts/previous_release.sh`); the stall came seconds later |
| 222 (2026-12-11) | "x86: RAM above 4 GiB" (x32-2) | `netcheck cards`, while the loader read `netcheck` | x32 ran "x86: reproducible build" (02:16–02:21), then "build (aarch64)" under `nice` (02:21–02:24); the stall ended near 02:23 |

**What the stuck records show** (`logs/r221/x32-11`, `logs/r222/x32-2-05` on x32):
- the shell waits for the loader, the loader for `vfs_server`, `vfs_server` for `ata`;
- between the record's two readings, 2 s apart, the chain moved on: a reply had come. The kernel did not stop;
- every CPU was halted (`HLT`, interrupts on) when the CPUs were read.

**Measured here** (QEMU TCG, 4 CPUs, nothing else running): the 40 starts of `memtest` took 0.31–0.36 s each, the last no slower than the first.

**What is known of the reason:**
- A start reads its file through the legacy `ata` driver: PIO, polled, 2 ms of spinning, then 1 ms sleeps.
  - QEMU counted 30,049 reads of 1.25 KiB on average by round 221's 31st start: about a thousand requests per start.
  - Each request goes through QEMU's main loop. A host that delays those threads lengthens every one of them.
- `ionice` would not help on x32: its NVMe disk runs the `none` scheduler. Its 32 threads were not all busy by the 15-minute load (17).

Not measured: a start on x32 while a build runs in the other lane. A test is not proof, and these figures are QEMU's (MC-12.1, 12.2).

## Plan

1. When no candidate is gated, measure on x32: the 40 starts of the normal suite with "x86: reproducible build" running in the other lane, and without it.
2. If the build is what slows them, keep compile-heavy groups away from the QEMU groups of the same machine. This covers the builds of `previous_release.sh` and `reproducible.sh`, which run at normal priority; `land.py` lowers only the `build (…)` groups. Ways to do it: lower their priority as well, or place them on a lane whose machine runs no QEMU group meanwhile.
3. If not, look at the disk path with DRV, whose `ata` it is (a request, not a change here).

The 8 s wait is not raised: a program's start is the step being checked.

## Acceptance criteria

1. The measurement on x32, with and without a build beside it, recorded here.
2. The change its result calls for, or the reason none is made.

## Related

- [262-KRN-0348](262-KRN-0348-tasks-leave-a-cpu-that-zeroes.md): round 220's stall, which had another cause (a CPU zeroing a large block).
- 000-KRN-0234: the stuck record's two readings of the tasks.
