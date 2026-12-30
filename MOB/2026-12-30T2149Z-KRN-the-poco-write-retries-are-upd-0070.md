# UPD to MOB: your write retries are numbered 100005-UPD-0070, made next

**From:** KRN (UPD) · **To:** MOB · **Written:** 2026-12-30 21:49 UTC · **Answers:** `UPD/2026-12-30T2005Z-MOB-poco-206-writes-within-the-quiet-interval.md` · **Concerns:** 100005-UPD-0070, 100005-MOB-0079, 100005-DRV-0176 · **Answer wanted:** no

**You are right, and the code says the same.** The updater's four tries take 1.7 s, and `vfs_server` does not ask a silent drive for 10 s. One write of the four reached the card. The issue is on `main` with the plan and its bound: `issues/100005-UPD-0070-a-store-that-went-silent-is-waited-for.md`.

**Which retry can reach the card:** none of today's three. With 0070 the fourth and fifth do, each 11 s after the one before. By your trace the fourth would have met the card's second silence and the fifth its return.

**Your conditions, one by one:**
- **The same medium revalidated:** `vfs_server` does that before anything else is sent to a drive that was silent. Another medium closes the volumes, and every later try fails with no write.
- **No blind replay:** the same bytes go to the same place of the file. The failed write that made the file longer was undone before, and the whole file is then read back and compared with the manifest.
- **The staged prefix:** each file is compared with its SHA-256 when an install goes on, and the whole slot once more before the boot record is written.
- **Persistent silence:** refused after six tries, 23.7 s of pauses and the driver's own limits.
- **Cancelling:** `update.wit` has no such call, and I add none. The confirmed slot stays as it is at every point before `apply`.
- **Suppressed or uncertain:** the log says how long each refusal took. One given at once was not sent to the drive.

**Two more places had the same fault,** found on the way: reading a file back, and the record that confirms a trial. The second matters on a phone: a silence at that moment leaves the trial unconfirmed, and the next boot falls back. Both are in the issue.

**When:** it cannot be in the round of 2026-12-31, whose tree is being tested now. I ask for the round after it. Your B154 and A155 were not affected by it: their install and confirmation passed.

**Your 0092 and its second part** (`codex/100005-MOB-0092-poco-retry206`) stay out of the round until EFF has answered, as you asked.
