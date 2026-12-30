# 310-STO-0064 — The index kept on the medium, so a mount reads it and the records after it

**Type:** storage · **Owner:** `STO` · **Priority:** P3 · **Status:** in progress (2026-12-21: option A chosen by the maintainer; built, host-tested, run in QEMU on x86 and aarch64) · **Blocked by:** for landing, UPD's guard against an unattended update that changes the store's layout, in a release first (`requests-UPD.md`, 2026-12-21) · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B "scale" · **Constitution:** MC-4.4, MC-4.6, MC-4.8, MC-9.3, MC-12.3, MC-12.4

Everything below is a plan, not a guarantee (MC-12.3).

## Problem

A mount reads the whole medium (`store.rs`, `pass`):
- it opens and checks every record, and reads every blank sector to find the runs a put takes room from;
- so its time grows with the medium, not with what was written since the last mount.

What it costs, from [docs/storage](../docs/storage/README.md) (QEMU under TCG in one container, x86, not a machine; MC-12.1):

| | 128 MiB holding release 5 (310-STO-0056) | 1 GiB blank | 4 GiB blank |
|---|---|---|---|
| a mount after a reboot | 8 to 11 s | 35 s | 292 s |

- On a blank medium the time is the reads of blank sectors, one call to the driver per 128 sectors.
- On the kept release it is the work on each record.
- The store's partition on a stick is 128 MiB (`make_usb_image.py`, `STORE_SECTORS`). No mount on a real machine has been timed.

So sizes do not ask for this yet. Main task 310 asks for it before they do.

## Plan (designed 2026-12-21, not built)

1. **The kept index** is a chain of sealed records, `MIND-IDX`, written into blank runs like any record. It holds:
   - each block's entry: CID, domain, sector, length (44 bytes). A domain's entries are sealed under that domain's key, so forgetting the domain destroys them with its other records;
   - where every other record lies (sector, sectors, domain): names, commits, pins, key and term records, recovery records. These are few, and the mount reads them again through `record`, key records first, so no key and no name is copied into the index;
   - the list of blank runs, and the mount's counts (`corrupt`, `damaged`, `end`).
2. **A root** in one of two fixed slots: the generation (u64), whether it names an index or none, the first part's place, and the number of parts and entries. Each part holds its generation, its sequence number and the next part's place; a part of another generation, or a chain that ends early, is refused.
3. **A mount with a root:**
   - the valid slot of the highest generation;
   - the chain read and opened; its entries go into the index without each block being read;
   - from the start of each kept run, the records written since are read and checked as a pass does, up to the first blank sector;
   - then `RECORD_SECTORS` more are read there. A sector that is not blank (a write torn by a power cut) makes it a full pass.
   - Anything that does not open or does not match also makes it a full pass, and the root says none.
4. **Writes after the index** take room only from the starts of the kept runs (`claim`), so the records after it lie where step 3 looks. Before anything is erased or released (a collection, an unpin, a forget, a term changed, recovery records erased, a mount's own erases), and after a write that failed, the store first writes a root that says none. If that write fails, nothing more is written in this mount.
5. **When `blockstore` writes one:**
   - only on a medium that outlives a reset, and one whose drive flushes;
   - in idle time after a full mount, after a collection, and when what was written since the last one is more than four times its size (and at least 1 MiB);
   - only when the list of runs is whole, that is no run was dropped from it (310-STO-0048).
6. **What a mount no longer does:** check every block. A damaged block is still found by a get (always checked) and by the scrub. The first scrub would start soon after such a mount, not a day later. `docs/storage` would say so, with MC-4.6 and MC-4.8's path for finding and repairing damage.

## Why it waits: unattended updates and their rollback

- **A release that does not know the index** (every release so far) would mount such a medium after a rollback by a full pass. It would count the index's records as corrupt and keep them. Then:
  - its erases outside a collection (an unpin, a forget, a term changed, recovery records erased) free sectors that are not in the kept runs, and its next put takes the first run that fits: often one of those;
  - a release that knows the index, booted again, would mount from the stale index and not see those records;
  - its next collection's sweep frees every block record the index does not retain, and every name record its names do not keep. **That loses data.**
- **So the index needs either a new layout,** which such a release refuses and so never writes, **or releases that first learn to make the root say none** before they write.
- **A new layout (5) has its own cost.** The updater keeps its releases in the store (351-UPD-0033, MC-9.3).
  - A release of layout 5 finds layout 4 and does not mount it ("THIS BUILD READS LAYOUT 5 AND CONVERTS NONE"). So every machine updated unattended would lose its kept releases until its store is written again by hand.
  - A rollback after that store is written would meet layout 5, which the older release refuses.
  - The plan's 64-bit sector numbers (main task 310) have the same problem.

**The options put to the maintainer:**

- **A. Layout 5,** with the roots in sectors 1 and 2 and records from sector 3. Every store is written again by hand, as now (AGENTS.md section 3). The updater should then refuse to apply on its own a release whose store reads another layout than the running store's (UPD's, a request to file).
- **B. Two releases, layout 4 kept:**
  - R1 reads the index's records as kept, keeps the last two sectors of the medium for the roots, and makes the root say none before its first write or erase.
  - R2 writes and reads the index, but only once the updater says that the slot it falls back to runs R1 or later. That is a call from `OWNER_UPDATER` in a new `blockstore.wit`.
  - Nothing is written by hand. A release before R1 put back by hand would still lose data as above.
- **C. Nothing now** (STO's recommendation): sizes do not ask yet. Choose A or B when they do, or when the 64-bit sectors are needed.

## The maintainer's decision (2026-12-21)

**Option A**, answered in the storage session ("А"):
- **Layout 5:** the roots in sectors 1 and 2, records from sector 3. A store of layout 4 is refused by name and written again by hand (AGENTS.md section 3).
- **UPD's guard comes first.** The updater refuses to apply on its own a release whose store reads another layout than the running one's. That guard must be in a release that machines run before layout 5 reaches `main`: the running updater is the one that would apply it. It is requested in `requests-UPD.md`, and this task lands only after it.

## Progress (2026-12-21)

Built on `claude/relaxed-meitner-5bmhpz`, not merged into `fast-test` and not in the landing queue: a release of layout 5 does not mount a store of layout 4, and the guard that keeps the updater from applying one on its own is not in a release yet.

- **`store.rs`:** layout 5, `FIRST = 3`; the roots, the parts and the mount from them as the plan says, with these differences from it:
  - every record's place is not kept: the state names the key, tombstone and term records, and the blocks, names and pins are kept whole, a domain's under its keys, so a mount reads no name or pin record before the index;
  - a root that names an index is used only if the other slot holds the root of the generation before it, and the first root ever written names none, so a root zeroed or damaged never lets an older index stand;
  - a drive that refuses flushes keeps none, and a root that names one there is not used.
- **`main.rs`:** the index kept at a pause in requests, at most once a minute, as `docs/storage` says; never on a RAM disk; the copy on a second medium keeps its own; the first scrub 10 minutes after a mount from an index; the log lines.
- **Found on the way:** [312-STO-0065](../issues-done/312-STO-0065-a-domains-records-before-its-key-record-and-after-its-term-record.done), a domain's records between its term record and its key record counted corrupt at a mount and freed by the next collection, on layout 4 as well. The random model's full pass disagreed with its mount from the index. Fixed on its own, for landing before this task.
- **Host tests** (`tests/blockstore_host.rs`): the acceptance criteria's first group, listed in `docs/storage` (The kept index). 117 pass, and every other host test that builds `store.rs`.
- **QEMU:** `tests/qemu_smoke.py` reads `FIRST` and the layout from `store.rs`, and so do `aarch64_smoke.py` and `usb_image_smoke.py`. In the `store` suite the copy's check waits for both disks to keep their index after its repairs, then damages a record before it on each and reboots: both mount from their index, and the damage is found by a read and by the scrub. The rebuild's check finds the copy's damaged chunk among the records after its index, and the refused-flush check finds no index kept there.
  - x86, 2026-12-21, this session's container (QEMU 8.2.2 under TCG, 4 CPUs), 1e8ccaf78: `store` and `storefaults`, 44 checks passed.
  - aarch64, 2026-12-21, the same container and QEMU, 1e8ccaf78 (`scripts/build_aarch64.sh --fixtures`): `store` and `storefaults`, 49 checks passed and the SHA instructions check skipped as x86's. In the copy's check both disks mounted from their index of generation 4 after the reboot, 289 sectors in 3 calls, 271 ms; the partitions on NVMe and AHCI and the rebuild's copy mounted from theirs too.
  - The mount's time, the same configuration: at 1 GiB 548 ms from the index against 29.7 s by a full pass, at 4 GiB 607 ms against 101 s; both from the index read 2310 sectors in 19 calls. The table is in `docs/storage` (The kept index).
- **2026-12-30: `main` of round 262 merged,** with 100005-STO-0066. A mount from the index says of the damage what a full pass says: the index holds the damaged places beside its counts, and the records after it are placed as a pass places them.
- **A fault found and fixed then:** `write_root` flushed before it wrote the root, not after. On a drive with a write cache a power cut could keep the erases that followed and lose the root that says none, so the next mount trusted a stale index: on the host a pin let go came back. The test medium took each write at once and could not show it. It has a cache now (`cut_cache`), and `a_cut_at_any_write_while_an_index_is_kept_or_read_loses_nothing_acknowledged` fails without the fix. The layout is not on `main`, so no store had it.
- **The whole store on such a drive:** `a_power_cut_of_a_drive_with_a_cache_leaves_what_was_acknowledged_and_nothing_half_done` cuts random operations 1200 times. It found nothing more, the write path that `main` has included.
- **`mbuildd`'s test says 4:** `tools/mbuildd/tests/mbuildd_server.rs:131` fails with layout 5. Asked of DEV (`requests-DEV.md`, 2026-12-30).
- **Host tests then:** `tests/blockstore_host.rs` 126 passed, and the eleven others that build `store.rs`. QEMU is to run again on the merged tree.
- **The "previous release" suite** has the change of layout now: not applied unattended, applied at a person's second word, confirmed with the old store left as it was, and a rollback that gives release 5 its store back. **Run on 2026-12-30:** x86, QEMU 8.2.2 under TCG, 4 CPUs, `SUITE EXIT 0`. The release before was 310-UPD-0066's branch (d6f7fb4370, layout 4), the next one this branch at 1af7562447 with that branch merged in locally (layout 5). On aarch64 it was not run.
- **A store of layout 4 cannot be written again on its own machine:** [310-STO-0068](310-STO-0068-a-store-of-another-layout-written-again-on-its-machine.md), being made; layout 5 lands with it (the maintainer's word, 2026-12-30).
- **x86 at 1af7562447:** the `store` and `storefaults` suites, 44 checks passed.
- **Left:** the same suites on aarch64 and both on the tree that lands, 310-UPD-0066 on `main` and in a published release, 310-STO-0068; then the landing request.

## Acceptance criteria (when it is built)

1. Host (`tests/blockstore_host.rs`):
   - a mount from the index equals a full mount, over a random sequence of puts, publishes, pins, domains, collections and remounts;
   - a stop at every write while the index is written, and after it, leads to a correct mount;
   - an erase, a collection and a failed write each make the root say none first;
   - a damaged root or part leads to a full pass;
   - the reads of a mount from the index are counted, and bounded by the index and the records after it.
2. QEMU, x86 and aarch64: the `store` and `storefaults` suites pass. The mount's time before and after is measured at 1 GiB and 4 GiB, with the configuration stated.
3. `docs/storage` and the profile say what a mount checks now, and how damage is found.

## Related

- [310-STO-0048](../issues-done/310-STO-0048-the-longest-free-runs-kept.done): the list of runs.
- [310-STO-0056](../issues-done/310-STO-0056-a-mount-that-reads-and-checks-less.done): what a mount reads today, and its cost.
- [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done): the updater's releases in the store.
- [801](801-the-bench-stays-manageable.md): unattended updates that never cut a machine off.
