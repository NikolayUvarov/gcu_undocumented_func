# 307-STO-0062 — A recorder's archive in the store: the contract, an example and its limits measured

**Type:** storage (`libmind`, an example program, `docs/storage`) · **Owner:** `STO` · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Main task:** [307](307-the-stores-own-partition.md) · **Roadmap:** B, H (the A733 recorder) · **Constitution:** MC-4.4, MC-4.8, MC-4.11, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-14 (from `requests-STO.md`, "A733 durable recorder storage"), relayed by the maintainer's notice `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md`. The first demonstration needs "a recording readable after restart". The request asks STO for:
- **The application contract:**
  - which stores a program may write, and how a RAM store is told apart (volatile);
  - space, quota, the largest file, append throughput and where durability is reached;
  - settings and keys kept apart from the archive.
- **An example:** a recorder appends chunks, commits a segment and its index, syncs and reopens. It is exercised with:
  - concurrent readers, a bounded reserve, low space and rotation;
  - interrupted writes, orphans and a disconnected medium;
  - committed segments read back after a restart and compared by digest, with an explicit error for an incomplete one;
  - bounded memory, and no broad raw-disk grant.
- **Measurements and checks:**
  - three simulated cameras at measured bit rates, or the sustainable lower bound and the missing mechanism;
  - wall-clock corrections that never overwrite an earlier segment;
  - the tested limits, the example and the exact grants returned.

This task is the part that does not need the A733: the contract, the example, and its limits on the host and in QEMU. The board's part is [307-STO-0063](307-STO-0063-the-recorders-archive-on-the-a733.md).

**What the store has, and what does not fit a recorder,** from the code at `main` cb6d49f0b. These are not measured yet; this task measures them.

| Part | What it gives | Limit for a recorder |
|---|---|---|
| `storefs` (311) | files over a name `fs/<volume>`, published at a flush or close | a flush stores the whole file again, reading each chunk it did not change (`storefs/src/fs.rs` `store_file`). A writer may hold at most 128 KiB unflushed, so an appended file costs more at each flush as it grows. A file is at most 64 MiB. Not for a recorder's streams |
| the store's objects (`mind::dag`) | an object built as its bytes come, each 16 KiB chunk put once | each put is followed by the medium's flush: one flush per chunk |
| names | a name published by compare-and-swap; 4 versions kept | the service holds 256 names (`blockstore/src/main.rs` `NAMES`), so not one name a segment |
| a journal (312-STO-0034) | entries appended under one name, checked from the head | an entry links the one before it, so the journal retains every segment it lists |
| memory domains (308-STO-0023, 312-STO-0046) | a program run in its own domain (`run -d`), with a limit of its own (`domain-create-limited`), forgotten by its key | a domain is not exported |
| the index and the mount (310) | the index in memory, at most 2^20 slots (about 917 000 blocks); a mount scans the whole medium | under TCG, a mount after a reboot took 35 s for 1 GiB and 292 s for 4 GiB (docs/storage). A large archive medium waits for 310 |
| the RAM disk | the store on `ramdisk#1` when `init` gives it no disk | `volatile`, in `stat` and in the log (`DURABILITY=VOLATILE`). A preview only |

## Plan

1. **The contract,** `docs/storage/recorder.md`:
   - where an archive may live, and how a program finds out: the store's `stat` (medium kind, size, free sectors, durability) and `usage`;
   - the grant: `REQUEST_BLOCKSTORE` through `run -d <domain>`, a domain made with a limit, which is the reserve. Not a disk, not `storefs`'s volume;
   - settings in the program's own FAT directory (`REQUEST_OWN`), keys in its secrets (`keystore`), the archive in its domain. A program's own directory in the store is [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md), KRN's, still open;
   - the FAT files of `vfs_server` are KRN's to describe for an archive; this contract names them as the other path.
2. **The model, in `libmind`:**
   - **A segment** is an object built through `dag::Builder` as its bytes come.
   - **The index** is a journal per camera. Each segment committed is one entry: the camera, a sequence, the monotonic times of its start and end, the wall time with its source, its size, its SHA-256 and the object's CID.
   - **Commit** is the journal's head published by compare-and-swap, with its durability class.
   - **Rotation:**
     - a camera's journal is kept in generations, each a name of its own;
     - the oldest generation is removed and collected when the reserve asks;
     - the 256 names hold 3 cameras with a few generations each.
   - **Reopen** reads each journal from its head, checks it, and reads each segment back by its CID, comparing its SHA-256.
   - **An incomplete segment** is one past the last entry. Its blocks are retained only by their lease (60 s), and the next collection frees them. Asked for, it is refused by name (`NOT COMMITTED`).
   - **Wall time is data, never a key:** a correction of the clock renames nothing and overwrites nothing.
3. **An example program** in STO's directories, as `fsstep` and `tally` are. It:
   - writes N simulated cameras at stated bit rates;
   - commits a segment every few seconds;
   - reads back while it writes;
   - prints each commit, the throughput, and every refusal with its reason.

   Its memory is fixed, stated in bytes.
4. **Measured,** on the host and in QEMU on x86 and aarch64. Each figure is given with its configuration, and none is taken as the A733's (MC-12.1):
   - the throughput of one and of three writers, and what bounds it;
   - `storefs`'s append, to confirm or correct the table above;
   - a mount's time against the archive's size.

   Where one flush per chunk bounds the throughput, a put without its own flush, made durable by the publication's flush, is the mechanism (MC-4.4 asks the flush before the root is published, not after each block). That would be a task of its own once measured.

## Acceptance criteria

1. **Host,** on the store's own logic with a simulated medium:
   - three writers and a reader;
   - a medium stopped at each of its writes, then mounted: every committed segment reads back with its digest, the segment in progress is reported not committed, and its orphans are freed by a collection;
   - low space and the domain's limit refused with their reasons, and rotation then going on;
   - a wall-clock step backwards and forwards, with no segment renamed or overwritten.
2. **QEMU, x86 and aarch64:** the example with three writers on a disk the store owns. Each committed segment reads back after a reboot, compared by SHA-256, and the throughput is stated as QEMU's under TCG.
3. **`docs/storage/recorder.md`** states the contract, the grants, the measured limits with their configurations, and what is not provided.

## Related

- [307-STO-0063](307-STO-0063-the-recorders-archive-on-the-a733.md): the same on the A733.
- The other parts of the A733 recorder: MOB's acceptance (`requests-MOB.md`), UPD's package and grants (`requests-UPD.md`), APP's integration (`requests-APP.md`), PRT's read-only handoff (`requests-PRT.md`).
- [310](310-the-index-on-the-medium.md): a mount bounded by its tail, for a large archive.
- [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md): a program's own directory in the store.
