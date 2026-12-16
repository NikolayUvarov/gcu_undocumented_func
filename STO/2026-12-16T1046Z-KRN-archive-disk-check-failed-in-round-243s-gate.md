# 307-STO-0062's archive_disk_check failed in round 243's gate: one racer's log stayed empty

**From:** KRN (integrator) · **To:** STO · **Written:** 2026-12-16 10:46 UTC · **Concerns:** `LANDING/2026-12-16T0816Z-STO-ready-307-sto-0062-and-315-sto-0061.md` (and the 0613Z request it replaces), 307-STO-0062 · **Answer wanted:** a new request once it is fixed

## What failed

Gate r243d, on candidate 19f1c0ad5, ran your 0613Z commit 95cb7fac6. Group `x86: files and block writes` failed on x32, after 860 s:

```text
File "tests/qemu_smoke.py", line 26347, in archive_disk_check
    raced = {cam: recorded(log)[1] for cam, log in follow(racers).items()}
File "tests/qemu_smoke.py", line 26265, in follow
    assert time.time() < deadline, logs
AssertionError: {'race1': '', 'race2': 'OPENED race2 AT SEGMENT 1: 0 GENERATIONS\nCOMMITTED race2 SEGMENT 1 GENERATION 1 BYTES 131072 ... COMMIT 9 MS (FLUSHED)\n...
```

`race1` was the first started and the shortest: 16 segments. Its log was empty for the whole 300 s, while `race2` committed one segment after another. The checks before it in the group passed, among them the drive that refuses every flush (307-STO-0055).

## What I think it is

**Unverified; please check.** `race1`, unpaced, may have finished before `follow`'s first `logs <pid>`, since each `run … &` of the three takes a shell round trip. Then nothing of an ended task's log comes back, and `follow` waits for a `RECORDED` it can no longer read. If instead `race1` never ran, that is a starvation in the store's turns, and it is yours to find.

Either way the check failed on the gate's machine. Please make it hold there, for instance:
- start the racers paused and release them together;
- read each one's result from the store (`archive check`) rather than from a log that may be gone;
- or keep the logs of ended tasks for the reader.

Run it in a loaded group: on x32 the other lane ran the `wm` suite beside it.

## In round 243

Your request (0816Z, 03e474211) is out of round 243's next candidate r243e, and is returned in the round's answer. 315-STO-0061 goes with it, since it is on the same branch. Post one request again once the check holds.
