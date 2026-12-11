# 000-KRN-0349 — A program's start from the x86 suites' IDE disk took more than 8 s beside another gate lane

**Type:** tests, the landing gate (`tests/qemu_smoke.py`, `scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-11) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.1, MC-12.2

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

## Progress

- **2026-12-11, measured on x32** (32 threads, QEMU 8.2, no candidate gated, tree 31777413d). Lane x32 ran "x86: x2APIC" with each `run` command timed by a wrapper around `tests/qemu_smoke.py`; the tree was not changed. Lane x32-2 ran the build beside it, started 45 s before.

  | Beside it on x32-2 | Load (1 min) | The 40 `memtest` starts | The group |
  |---|---|---|---|
  | nothing | 0.1–1.1 | 0.25–0.32 s | PASS, 226 s |
  | "x86: reproducible build", as the gate runs it | 53–85 | 0.26–**6.1 s**; a `run memtest endpoints &` took **11.2 s** | **FAIL**, 119 s |
  | the same build under `nice -n 10` | 48–75 | 0.33–0.61 s | PASS, 271 s |
  | this branch's `reproducible.sh` (its compile at nice 10) | 44–68 | 0.35–0.52 s | PASS, 270 s |
  | this branch's "x86: an update from the previous release" (it built the previous release) | 7–70 | 0.35–0.56 s | PASS, 250 s |

  - **The cause:** the build at full priority. Its compile jobs outnumber x32's threads, and the other lane's QEMU waits for a CPU.
  - **The build's own cost at nice 10:** 292 s and 293 s instead of 287 s. Both of the branch's builds gave the same 145 files.
  - **The update group with the branch's script:** PASS in 223 s.
- **The change**, plan item 2. `scripts/reproducible.sh` and `scripts/previous_release.sh` run `02_build.sh` at `nice -n 10`, as `land.py` already does for the `build (…)` groups. Only the compile is lowered: the update group's own QEMU keeps its priority.
- **Not changed:** "host tests" (`cargo test`). No stall was seen beside it, and nicing the whole group would also slow its timed cases. The 8 s wait is not raised.
- These are QEMU's figures on x32 (MC-12.1). They show what the build does to the other lane, not a property of the kernel.

## Related

- [262-KRN-0348](../issues-done/262-KRN-0348-tasks-leave-a-cpu-that-zeroes.done): round 220's stall, which had another cause (a CPU zeroing a large block).
- 000-KRN-0234: the stuck record's two readings of the tasks.
