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
| a new file; a file made shorter | 0 | 0 |

- A new directory is worse than the others: its cluster is named before it is cleared, so it shows what the cluster held before.

## The order that holds

One flush between two steps, wherever the second makes the first dangerous:

1. **Remove, truncate:** the entry (and the chain's new end) first, then the clusters are freed.
2. **Append:** the new clusters' marks first, then the link to them. It matters only when both do not lie in one FAT sector: once in 256 clusters on FAT16, once in 128 on FAT32.
3. **A directory made or grown:** its cleared sectors first, then what names them.
4. **Rename:** the new entry first, then a moved directory's `..`, then the old entry goes. No flush when all of it lies in one sector.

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

## What this does not show

- A drive that reorders writes across a flush it answered, or that tears a sector.
- The free count in FAT32's FSInfo sector after a cut: the tests do not look at it.
