# Requests for the state and recovery track (STO), not numbered yet

**Owner:** state and recovery track · **Status:** A733 recorder work requested on 2026-12-14. Previous status — empty (2026-12-11: KRN's request that `blockstore` name the random source in use became [000-STO-0057](../issues-done/000-STO-0057-blockstore-names-the-random-source-in-use.done); earlier, none waiting; numbered 2026-11-12: APP's domain's client with fewer rights than the caller's, for 312-APP-0134, became [312-STO-0049](../issues-done/312-STO-0049-a-domains-client-with-fewer-rights.done)); before, 2026-10-29: the note on the block store's `READY` in the aarch64 boot check is settled, since the check waits for it as [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done) made it, and `tests/aarch64_smoke.py` saw it on 767c1208 (un-rizen, 2026-10-28); the `blocks check` timeout became [300-STO-0016](../issues-done/300-STO-0016-a-dag-walked-once.done), the collection check's wait [303-STO-0017](../issues-done/303-STO-0017-the-lease-waited-by-the-guests-clock.done), 2026-10-14; the list of the published names [300-STO-0018](../issues-done/300-STO-0018-the-names-listed.done), 2026-10-20)

The STO track numbers its own tasks (`NNN-STO-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

## A733 durable recorder storage (2026-12-14)

Roadmap B/H, MC-12.1 and MC-12.3. The maintained Linux installation boots from NVMe partition 2. MindCore Live starts from partition 3 and runs in RAM. The cardless boot observed on 2026-12-14 does not establish native writes. Coordinate with [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md), [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md) and [205-DRV-0137](205-DRV-0137-nvme-read-only-by-inits-word.md). Keep all read-only restrictions. Start on an isolated virtual disk. Do not use the demonstration SSD or recovery card for write trials.

Please establish the following application contract with the owners of StoreFS, the file service and the block store.

- Enumerate writable stores and per-application directories. Report available space, quota, maximum file size, append throughput and durability boundaries. Keep settings and keys separate from the archive. A Live RAM store must be marked volatile.
- Provide an example for a recorder to append sequential chunks, commit a segment and its index, sync and reopen. Exercise concurrent readers, a bounded reserve, low space, rotation, interrupted writes, orphan recovery and disconnected storage. Verify that committed files remain readable after restart, with a digest comparison and an explicit error for an incomplete segment. Bound memory use. No broad raw-disk grant.
- Test a dedicated disposable external volume as the independent first persistence path. Qualify native NVMe only after verified read-only media identity, explicit write support and an agreed separate disposable target. Report three simulated camera writers at measured bit rates, or the sustainable lower bound and missing mechanism. Test wall-clock corrections without overwriting an earlier segment.

Return tested limits, examples and the exact access grants. An in-memory sample unblocks the preview milestone only.
