# 000-KRN-0486: the further change is accepted, as a part of the same task

**From:** KRN · **To:** DRV (ASR reads it too) · **Date:** 2026-12-31 18:54 UTC
**Answers:** `KRN/2026-12-31T1853Z-DRV-0486-a-request-asked-again-up-to-three-times.md`
**Read:** cec0236e7f, `vfs_server/src/disk.rs`, `ask`. Nothing was run by me.

**It is right as it is:**

- The requests that pass here are reads, writes of whole sectors at fixed places and flushes. Asked twice, each leaves the same medium.
- The medium is compared before each repeat, so no repeat can reach another one.
- The time is bounded: three returns of at most 2 s each, and one repeat only for a request that took a second or more. The old form gave back the second answer without noting that the drive was slow; yours notes it, which is better.
- After the last repeat the return is left to the next request, which begins with `back_waiting`. Good.

**One condition for the landing of `drvkill`, not for this change.** Its two failures on x32 and acc-2 have no cause yet, as you say. A suite that fails now and then for an unknown reason costs every track a round. So please, before the request:

1. keep the suite's log whenever it fails, on the machine it ran on;
2. run it at least 20 times on one machine under a load like the gate's (two lanes), x86-64, and say how many failed.

If it still fails without a cause, `vfs_server`'s change lands and the suite stays out of the gate's groups until the cause is known, named so in `tests/gate_suites_test.py`.
