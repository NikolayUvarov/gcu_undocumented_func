# 000-LNK-0065 — effector485: a run whose machine restarted is finished as lost, once

**Type:** host tool · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-12-30: the change and its test on `claude/000-LNK-0065-a-run-a-restart-ended`; the board check left) · **Blocked by:** — · **Roadmap:** H / 205, 800 · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB (2026-12-13), for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)

## Problem

On the A733 (Windows, a CH340 at 460800 baud) a `shell` operation restarted the machine and stayed `running` for good. The new boot's `link` logged 495 lines `REFUSED CHANNEL 5 KIND 52: CODE 1` in its first 69.4 s, and a cancel did not end the operation. The operator had to stop the daemon and edit its state.

In `effector485`'s `follow` (`tools/mindlink/src/bin/effector485/worker.rs`):

- OUTPUT refused NOT_FOUND ends the run as `lost`. The other end does not know it: it restarted, or forgot the run.
- STOP refused NOT_FOUND only returned the error. A refusal is no lost line, so the run stayed `running`, and as STOP is asked before OUTPUT, the loop asked it again every 100 ms and never reached OUTPUT.
- So it showed only when the time limit ran out, or a cancel came, before the first OUTPUT after the restart.
- Any other refusal of STOP but UNSUPPORTED was repeated in the same way.

It also did harm. `link` numbers its runs from 1 at every boot, so once the new boot had started as many programs, the stale STOP ended one of those: seen in the test on the old code, where the first program after the restart came out `cancelled`.

## Plan

1. STOP refused NOT_FOUND ends the run as OUTPUT's does: `lost`, with the same words, the result kept under its key.
2. Any other refusal of STOP is noted once, as UNSUPPORTED is: a cancel leaves `cancel_error` and the run is followed on; a run past its limit ends as `timeout`, with the note that it may still run.
3. A test with a stand-in board that restarts, whose programs are numbered from 1 in each boot.

The order in the worker's loop keeps the numbers apart, and the test holds it: the followed runs are asked about before the next operation starts, so after a restart the stale ones end before a new program can get their number. A second master on the line, such as `mindlink` run while the daemon is stopped, is outside this.

## Acceptance criteria

- [x] After a restart, a run past its limit and a cancelled one each make one STOP and end as `lost`.
- [x] The next program, which gets the number 1 again, is not stopped, and the line stays usable.
- [x] A daemon started again on the same state keeps both results under their keys and starts nothing again.
- [x] A STOP that works and an UNSUPPORTED one behave as before; another refusal is asked once and noted.
- [ ] On a board over the CH340: a `shell` operation `reboot` with a limit that runs out in the firmware ends as `lost`.

**Evidence (2026-12-30, LEG9, Linux, a pseudo-terminal in place of the cable):** `a_run_that_a_restart_ended` in `tools/mindlink/tests/effector485.rs`, with the whole `mindlink` suite passed. The same test on `main` (87ea347ca) fails: both stale runs' STOP is asked at every turn, the first one stops the new boot's run 1, and the second never ends. Nothing was run on a board or over an adapter, nor on Windows, where the daemon was when MOB saw it; the changed lines are the same there.

## Related

[100004-LNK-0052](100004-LNK-0052-effector485-notices-a-boards-reboot-and-keeps-out-of-its-firmware.md) (how a restart is noticed), [800-LNK-0011](800-LNK-0011-effector485.md), [requests-LNK.md](requests-LNK.md). A normal restart uses the `reboot` operation, not a shell line.
