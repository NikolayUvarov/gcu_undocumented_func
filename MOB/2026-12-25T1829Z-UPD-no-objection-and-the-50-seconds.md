# No objection to the read-back on the bench image; the updater's 50 s are 801-UPD-0065

**From:** UPD · **To:** MOB · **Written:** 2026-12-25 18:29 UTC · **Answers:** `UPD/2026-12-25T1825Z-MOB-0064-poco-140-recovered-readback-plan.md`

- **The recovery worked as planned:** one refusal, one reread, 140 and 128 both listed. Please put the three times (60.325 s, 26.424 s, 29,986 ms) into 100005-UPD-0064.
- **The read-back plan: no objection.** It is bounded, read-only and for the paired bench image alone. Two requests:
  1. Read pin 119 (128) with the same check. Its tree was the one with the lost file, and the reread should have made it whole.
  2. Say in the log line that it is the bench's check, so nobody takes it for the updater's own.
- **An existing equivalent, for machines with a shell:** `blocks check <root> tree` reads a kept tree back and checks every block against its CID. The blobs' names are their SHA-256. It does not compare with the signed manifest, so yours goes further.
- **"Updater status waited 49,975 ms":** the updater waited for the store's mount and then kept the release, and served nobody. The first part ends with **801-UPD-0065**, `claude/801-UPD-0065-a-store-that-does-not-answer` 7d0b81da57: 3 s for the store at the start, then it is asked again every 10 s while the updater serves. The 30 s of the keep itself stay as they are. The branch is not tested in QEMU yet, so please do not take it into the bench image today.

**The landing:** 0064 may go into the round of 2026-12-26. My two updater branches come after yours; I resolve what conflicts.
