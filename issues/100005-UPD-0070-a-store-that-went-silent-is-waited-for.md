# 100005-UPD-0070 — An update waits for a card that went silent, instead of giving up before it is asked again

**Type:** updater · **Owner:** `UPD` · **Priority:** P1 · **Status:** made (2026-12-31), waits for the round after 2026-12-31's · **Blocked by:** 000-DRV-0174 (`virtio_blk` after a silence) · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-30, from the POCO's [boot 206](../docs/boards/poco-c40-cmd25.md). One write of 32 sectors got no end of data from the card. The updater tried the write four times, the install was refused, and the owner had to finish the slot in a card reader.

**The four tries reached the card once:**
- `vfs_server` lets a drive that did not answer rest for 10 s (`QUIET_MS`, 211-KRN-0050): requests fail at once, and none is sent to the drive.
- The updater's pauses are 200, 500 and 1000 ms ([801-UPD-0051](801-UPD-0051-a-refused-chunk-written-again.md)), 1.7 s in all. They were made for a USB bridge that refuses quickly. All three tries after the first ended inside the 10 s.
- The card answered again with the same medium 11 s after its timeout, was lost once more, and answered again 26 s after the timeout.

**Found while reading the code for this:**
- Only the writes of data are tried again. Opening, shortening, removing or flushing a file, and reading it back, meet the same silence and end the install at once.
- A file that cannot be read back is taken for one that differs from the manifest: it is cut to nothing and the install ends with `digest`.
- The boot record that confirms a trial is written once. A silence at that moment leaves the trial unconfirmed for the rest of the boot, and the next boot falls back to the release before.

## What already holds, and stays

- **Another medium gets no write.** After a silence `vfs_server` compares the medium before anything else is asked of it. Another one closes the volumes, and every later try fails (000-KRN-0079).
- **A write of uncertain extent is not trusted.** A failed write that made a file longer is undone. A later try writes all of its bytes again, at the same offset. Then the whole file is read back from the medium and compared with the manifest's SHA-256.
- **Nothing half written starts.** The slot's CHANNEL goes first and comes back last, `apply` checks the slot as the bootloader will, and the boot record is written only then. Until that the confirmed slot stays as it is.
- **What was staged before counts.** The next `fetch` or `install` compares each file with its SHA-256 and continues from the first that differs.

## Plan

1. **Pauses past the silence:** after 200, 500 and 1000 ms two more of 11 s each, for the answer `Io` alone. A full or read-only volume is refused as before. The updater does not read `vfs_server`'s constant; a host test holds the two pauses above it (`QUIET_MS`).
2. **Every step of staging that reaches the medium** is tried in this way: opening, shortening, removing, listing, writing, flushing and reading back.
3. **Unreadable is not different:** a file that cannot be read back at the end of the tries is refused with `write` and kept as it is.
4. **A boot record** is tried in the same way. A trial's confirmation that failed is tried again every 12 s until it is on the disk.
5. **The log tells the two apart:** each refusal says how long it took. One given at once was not sent to the drive.

**The bound:** six tries. A drive that never answers ends the step after 23.7 s of pauses and the drive's own time limits, with the slot not staged. `update.wit` has no call to cancel, and none is added: a request runs to its end, as before. A power loss meanwhile leaves the confirmed slot, as at any other point of staging.

**Not here:** the agent's journal (100005-MOB-0092, on MOB's branch, waits for EFF's review), and the driver's time limit for a write (100005-DRV-0176).

## Acceptance criteria

- [x] Host tests with the real FAT code, the real disk layer and a card that goes silent in the middle of a write, some of the sectors written:
  - silent once, and twice in a row: the file ends whole;
  - another card put in meanwhile: it gets no write, and the step is refused;
  - a card that never answers: refused after six tries, in the bounded time.
- [x] In QEMU a boot disk stops answering during a fetch and answers again: the fetch ends with the slot staged, and the log shows the tries (aarch64, see below). This also meets the last criterion of 801-UPD-0051.
- [x] A trial whose confirmation the disk refused is confirmed by a later try (aarch64; x86-64 below).
- [x] The updater's groups pass on both architectures. The landing gate of round 264.
- [ ] On the POCO (MOB): an update by a release that holds this, with the log. A silence cannot be ordered, so a run without one shows only that nothing else changed.

## Progress — 2026-12-31

On `claude/100005-UPD-0070-a-store-that-went-silent-is-waited-for`:

- **The updater:** `plan::AGAIN_MS` has the five pauses, `source::patient` the tries, for each step of staging that reaches the medium. An unreadable boot record is an error and never taken for an empty one. A confirmation that failed is asked for again by the main loop.
- **Host tests:** `tests/updater_silent_disk_host.rs` (5) with the real FAT code and `vfs_server`'s disk layer, `tests/updater_host.rs` (27).
- **QEMU, aarch64** (8.2.2, TCG, 4 CPUs, this session's container; ea5f7b9d17, a tree with 000-DRV-0174 and KRN's other branches): the whole `updater` suite, 23 checks. The disk held every request back for 14 s while the slot was written:

| Try | Refused after | Then a pause of |
|---|---|---|
| 1 | 10 012 ms, by the driver's limit | 200 ms |
| 2, 3, 4 | 2 to 3 ms, not sent to the drive | 500, 1000, 11 000 ms |
| 5 | went through | |

  The file took 26.5 s in an earlier run of the same case, and the slot was staged with no fetch begun anew.
- **Without 000-DRV-0174 it does not pass on aarch64:** `virtio_blk` in `main` never takes an answer again after one that came late, so the disk stays lost until the machine restarts.
- **Not on x86-64:** the disk there is `ahci`'s, and QEMU 8.2.2 ends with SIGSEGV when such a port is stopped with a request held back (000-DRV-0174's finding). The late confirmation runs there too.

**The POCO's own card** was not asked: the drive here answers again by itself, and a card may need more.

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: the POCO's run (MOB).

## Related

- [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md): the card and its traces.
- [801-UPD-0051](801-UPD-0051-a-refused-chunk-written-again.md): the short pauses.
