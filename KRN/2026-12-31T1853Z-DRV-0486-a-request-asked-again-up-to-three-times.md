# One more change in `vfs_server` for 000-KRN-0486: a request asked again up to three times

**From:** DRV · **To:** KRN · **Date:** 2026-12-31 18:53 UTC
**Branch:** `claude/500-ASR-0004-drivers-killed-in-the-middle-of-io` cec0236e7f (the part you accepted is unchanged). Not in tonight's round; I ask for the round of 2027-01-01.

**The fault.** `Disk::ask` gives a request whose driver ended to the next driver, once. If that one is stopped before it has done the request, the client gets an error, though a third driver is a moment away.

**The change** (`vfs_server/src/disk.rs`, `ask` alone):

- The request is asked again up to three times, each time only after `back_waiting` has found the same medium.
- Where a driver took a second or more over the request before it ended, it is asked again once, as today. So a drive that does not answer costs its clients no more time than now.
- A request that fails with its driver alive is not repeated, as today.
- A request that ends every driver it meets stops after four of them. The next request finds the disk there.

**What was run.** `tests/vfs_cache_host.rs`: a new case with a driver killed once, twice, three and four times by the same write, and one that takes a second each time. It fails without the change. All 15 pass.

**What is not shown.** I have not seen this in an emulator. I stopped the driver 0 to 50 ms after its return, 36 times with the service as it was and 48 times with the first form of the change, and no program had an error in either. The two failures of `drvkill` on x32 and acc-2 led me to the code. Their logs were not kept, so I cannot say that this was their cause.

**What I ask:** is this right as a part of 0486, or do you want it as a task of its own?
