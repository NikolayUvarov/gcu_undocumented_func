# 63. A FAT volume and a power cut

What a FAT16 or FAT32 volume looks like when the power goes in the middle of a change, which order of writes keeps it usable, and how that is tested without cutting any power. Found on 2026-12-30 for [000-KRN-0456](../issues-done/000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.done), [000-KRN-0457](../issues-done/000-KRN-0457-a-move-cut-short-keeps-the-file-under-one-name.done) and [100005-KRN-0459](../issues/100005-KRN-0459-a-phone-turned-off-on-low-charge.md).

**Scope:** `vfs_server/src/fat.rs` at 782d19f08b (before) and on `claude/000-KRN-0457-a-move-cut-short-keeps-one-name` (after); the host tests in `tests/fat_host.rs`; QEMU 8.2.2 under TCG, x86_64, 4 CPUs. No real drive had its power cut.

## A cache that writes in LBA order writes the FAT first

- On FAT the tables lie before the directories and the data. A write-back cache flushed in LBA order therefore puts the FAT on the medium before the entries that name its clusters.
- A cut in between leaves an entry whose clusters are free. The next file written would be given those clusters, so a careful mount check has to hold the volume read-only.
- Measured with a cache of 64 sectors, each change replayed one sector at a time and checked after each. Share of the cuts after which the volume is held:

| Change | FAT16 | FAT32 |
|---|---|---|
| remove | 16 of 46 | 22 of 58 |
| rewrite, or remove and create again | 10 of 416 | 16 of 433 |
| append | 16 of 2630 | 26 of 2656 |
| a new directory | 12 of 54 | 12 of 60 |
| a directory that grows | 12 of 34 | 12 of 37 |
| a file made shorter | 0 | 0 |
| a new file | 0 in LBA order; 1032 of 4544 in any order (below) | 0; 352 of 2300 |

- A new directory is worse than the others: its cluster is named before it is cleared, so it shows what the cluster held before.

## The order that holds

One flush between two steps, wherever the second makes the first dangerous:

1. **Remove, truncate:** the entry (and the chain's new end) first, then the clusters are freed.
2. **Append:** the new clusters' marks first, then the link to them. It matters only when both do not lie in one FAT sector: once in 256 clusters on FAT16, once in 128 on FAT32.
3. **A directory made or grown:** its cleared sectors first, then what names them.
4. **A new file's first bytes:** its clusters' marks first, then the entry that names the first. In LBA order the FAT comes first by itself; a drive that takes the writes since its last flush in another order needs the flush (see below).
5. **A name that ends exactly at a sector's end,** in a directory with old entries behind its end: the new end mark, in the next sector, first. Else what lay behind the old end is read as entries. Only a directory another system wrote is like that.
6. **Rename:** the new entry first, then a moved directory's `..`, then the old entry goes. No flush when all of it lies in one sector.

- **What a cut leaves then** is lost space (clusters marked and named by nothing) or a rename under both names. Neither is dangerous to write beside.
- **Both names** are two entries with the same first cluster, size and dates, and nothing else wrong. The mount can drop one by itself. Without that rule a cross-link holds the volume.
- **An entry must be written whole in one write.** With a cache of one sector, an entry written empty first and filled later was on the medium as an empty file for a moment.
- **After such a cut the two FAT copies may differ, and each is sound by itself.** That tells a cut flush from damage.

## A flush before the power goes is not enough while something still writes

- `init` flushed the volume at the start of a power-off and stopped the services after it. A program that kept writing left the volume dirty, with 20 clusters lost, also when the flush was made a second time just before `vfs_server` stopped.
- The file service has to write everything and take no further change, in one step (`settle`, `vfs.wit` 2.7). Then 16 of 16 closed files were whole and the volume clean, by `init`'s restart and by the shell's `reboot`.

## Testing it on the host

- The medium is a vector of sectors behind the driver's interface that records each write. A change is run once. Then every prefix of its writes is applied to the volume of before, and each result is mounted, checked and read.
- **Cache sizes of 1, 3 and 64 sectors find different faults.** One sector shows what is briefly wrong inside a single operation; 64 shows the LBA order.
- **The mount check writes too,** so its own writes are cut in the same way.
- **Taking each flush out alone** must fail the test. That is what shows each of them is needed.

## A drive need not keep the order between two flushes

- A flush orders what came before it against what comes after. Between two flushes a drive with a write cache may take the sectors in any order, so a cut leaves any part of them.
- **The order of the cache in front of the drive is then worth nothing.** A new file's entry was on the medium and the FAT sector that marks its cluster was not: a chain into a free cluster, and the volume held read-only. Found on 2027-01-01 by the `powerloss` suite ([000-KRN-0494](../issues-done/000-KRN-0494-a-new-files-entry-waits-for-its-chain.done)), which throws for each such sector whether it is there.
- **How often:** of the cuts of an update's write log (QEMU 8.2.2 under TCG, every 60th write, two throws each) 7 of 434 on `main` at c0312e75d1 (aarch64), and 12 of 498, 17 of 482 and 21 of 474 on a tree with larger releases. The suite boots one such cut with one fixed throw, so the sizes of a release's files decided whether it failed.
- **On the host** a model that throws for every cut finds it at once: 1032 of 4544 cuts while new files are written (FAT16, a cache of 64 sectors, three throws a cut), 352 of 2300 on FAT32 (one throw).
- **A cut at a flush's own length** still belongs to the writes before it: the drive has answered nothing yet. A model that counts that flush as done misses part of the cuts.
- **Every flush of 0456 and 0457 is needed in this model as well,** each found by the test when it is taken out alone. One is not: the flush after the second FAT copy is brought up (`level_copies`), since a copy still behind is brought up again at the next mount.

## What this does not show

- A drive that reorders writes across a flush it answered, or that tears a sector.
- Every order between two flushes: each cut is thrown one to three times, not through all its parts.
- The free count in FAT32's FSInfo sector after a cut: the tests do not look at it.
