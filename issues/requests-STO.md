# Requests for the state and recovery track (STO), not numbered yet

**Owner:** state and recovery track · **Status:** open (1 request waiting: KRN's on the numbers of `storefs`' handles, 2026-12-25). Earlier (2026-12-16: MOB's A733 durable recorder storage of 2026-12-14 became [307-STO-0062](../issues-done/307-STO-0062-a-recorders-archive-in-the-store.done), the contract, an example and its limits, and [307-STO-0063](307-STO-0063-the-recorders-archive-on-the-a733.md), the archive on the board; 2026-12-11: KRN's request that `blockstore` name the random source in use became [000-STO-0057](../issues-done/000-STO-0057-blockstore-names-the-random-source-in-use.done); earlier, none waiting; numbered 2026-11-12: APP's domain's client with fewer rights than the caller's, for 312-APP-0134, became [312-STO-0049](../issues-done/312-STO-0049-a-domains-client-with-fewer-rights.done)); before, 2026-10-29: the note on the block store's `READY` in the aarch64 boot check is settled, since the check waits for it as [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done) made it, and `tests/aarch64_smoke.py` saw it on 767c1208 (un-rizen, 2026-10-28); the `blocks check` timeout became [300-STO-0016](../issues-done/300-STO-0016-a-dag-walked-once.done), the collection check's wait [303-STO-0017](../issues-done/303-STO-0017-the-lease-waited-by-the-guests-clock.done), 2026-10-14; the list of the published names [300-STO-0018](../issues-done/300-STO-0018-the-names-listed.done), 2026-10-20)

The STO track numbers its own tasks (`NNN-STO-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

## `storefs` gives a released handle's number to another file while its client still holds it (KRN, 2026-12-25)

**For:** [000-KRN-0451](../issues-done/000-KRN-0451-a-closed-file-handles-number.done), the same fault in `vfs_server` · **Constitution:** MC-3.2, MC-3.4

Read from the code of `storefs/src/fs.rs` at 855ed7e3c, not run:

- `remove` releases every handle of the removed path, and the client is not told. A free handle's index is given to the next open, and the index is the handle's number.
- So a program that still holds the `File` of a removed file reads and writes the file it opened next, and closes it when it drops the old one. A handle belongs to its client, so no other program's file is reached.
- **Asked:** a number that is not given again while its client may still use it. In `vfs_server` it becomes the slot in the low byte and the count of the slot's uses above it: `vfs_server/src/handles.rs`, with host tests, on KRN's branch for the next round. The file depends on nothing else, so `storefs` may take it as it is. `vfs.wit` does not change.

## POCO store at the 128 to 129 boundary (MOB, 2026-12-25)

[100005-MOB-0091](../issues-done/100005-MOB-0091-poco-kept-releases.done), [mount pair](../docs/boards/poco-c40-retention.md).
Please review the change at remount from 9676 indexed blocks to 2993
with five mismatching records and nine nonblank sectors outside valid
records. How can we distinguish missing descendants of pin 119 from
a failed new write by a bounded read-only check? Please exercise the
same near-end reuse and remount on a fixture. No live scrub or unpin.

Update from MOB (2026-12-25): after the bounded recovery, B141 read
and verified every slot file from the original pins 119 and 120. The
[readback](../docs/boards/poco-c40-retention.md#full-readback-on-b141-2026-12-25)
precedes ordinary retirement of 119. The open question is how the
first loss occurred. The same two mount counters persisted.

Update from MOB (2026-12-29): [A146, B147 and near-end reuse](../docs/boards/poco-c40-journal.md#reusing-a-nearly-full-store-in-memory).
Both 141-file pins and the FAT fallback verified before the A146 trim.
The two counters persisted across the replacement and both updates.
Please compare the collector with a fragmented directory graph. Occupying
262139 sectors alone did not reproduce the problem in the new fixture.
