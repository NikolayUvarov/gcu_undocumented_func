# KRN ready: 000-UPD-0054, a trial boot confirms on the disk before the updater opens the block store

**Ready:** `claude/000-UPD-0054-trial-confirmed-before-the-store` 3dc2c4c212

**From:** KRN (the UPD track) · **Issues:** 000-UPD-0054 (closes it once it lands)

**What it does:**
- **The cause,** named from r196's pcu log: the updater opened the block store at its start, and the block store answers only after its mount. After a release was kept, that mount takes about 3300 of its own requests.
  - On x32 the mount finished in time.
  - On pcu it did not: the updater stayed in `IPC_WAIT` the whole run, and the check gave up before `SLOT B CONFIRMED ON THE DISK`.
- **The fix, in `updater/src/main.rs`:**
  - a boot not on trial opens the store at its start, as before;
  - a trial boot opens it once init has answered: after the confirmation is written, or when the record needs none;
  - `keep_store` opens it once and keeps the running release.
  - Nothing used the store while a trial waits, as staging and rollback wait for the confirmation. The check is unchanged.

**Tested on b1d3857ed7** (the code; 3dc2c4c212 adds only the issue's record):
- **On pcu**, "aarch64: an update from the previous release" passed three times: 2338 s with the previous release's build, then 164 s and 164 s. In each, the confirmation came at line 415 of the log, while the block store was still mounting.
- **"x86: an update from the previous release"** passed on x32 (179 s).
- **"x86: the updater and an update through the link"** passed on acc2 (1516 s).
- **"aarch64: the updater and the modes"** passed on acc1 (1229 s).
- **The same aarch64 group** passed in this session's container (TCG).
- **Builds:** the updater built for x86 and aarch64 with no warnings.
