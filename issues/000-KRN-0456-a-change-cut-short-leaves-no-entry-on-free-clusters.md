# 000-KRN-0456 — A change cut short by a power loss leaves no FAT entry on free clusters

**Type:** `vfs_server` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-30: made; x86 passed, aarch64 to run) · **Blocked by:** — · **Roadmap:** storage · **Constitution:** MC-4.8, MC-6.6, MC-12.3

**Found by:** KRN, reviewing MOB's 100005-MOB-0095 (2026-12-30)

## Problem

- **The cache writes its sectors in LBA order**, so in one flush the FAT reaches the medium before the directories.
- **A power loss in between** leaves an entry that names clusters the FAT already calls free. A reset by hand is the same.
- **The mount check then holds the volume** ([000-KRN-0215](../issues-done/000-KRN-0215-a-dirty-volume-is-checked-before-it-is-written.done)): it stays read-only until another system repairs it. On a board that is the boot volume, with `data/`, the boot records and the log.
- 0215 named the order and answered it with the hold. Nothing prevented it.

Measured on the host with `main` (782d19f08b), the sectors of a change replayed one at a time and the mount check run after each. Cache of 64 sectors, as in `vfs_server`; three files in the root and three in a directory:

| Change | FAT16, cuts that hold the volume | FAT32 |
|---|---|---|
| remove | 16 of 46 | 22 of 58 |
| rewrite (cut to nothing, then written) | 10 of 416 | 16 of 433 |
| remove, then create under the same name | 10 of 416 | 16 of 433 |
| append | 16 of 2630 | 26 of 2656 |
| a new directory | 12 of 54 | 12 of 60 |
| a directory that grows | 12 of 34 | 12 of 37 |
| a new file; a file made shorter | 0 | 0 |

The last two rows that hold are worse than a chain into free clusters: the new directory's cluster is named before it is cleared, so it shows what the cluster held before, such as another directory's old entries.

## Plan

The volume flushes its cache between two steps wherever the order on the medium matters (`Volume::barrier` in `vfs_server/src/fat.rs`):

1. **remove:** the entry, flush, then its clusters are freed.
2. **truncate:** the entry and the chain's new end, flush, then the rest is freed.
3. **append:** the new clusters' marks, flush, then the link to them. Only when they lie in another FAT sector than the link, once in 256 clusters on FAT16 and 128 on FAT32.
4. **a directory that grows, and a new directory:** its cleared sectors, flush, then the link or the entry that names them.

The cost is one flush more for a remove, a shortening and a new directory, each of which flushes already.

**What it does not do:**

- **A move** whose two entries lie in different sectors: [000-KRN-0457](000-KRN-0457-a-move-cut-short-keeps-the-file-under-one-name.md).
- **Repair** of a volume already held.
- **A drive that breaks its own order:** the model writes a flush in LBA order. Between two flushes the order holds on any drive that honours a flush.

## Acceptance criteria

- [x] No cut of the changes in the table leaves a volume its mount check holds, on FAT16 and FAT32, with a cache of 1, 3 and 64 sectors (FAT16) and 64 (FAT32). The files beside the changed ones are whole at every cut.
- [x] The same test fails with `main`'s `fat.rs`, and with any one of the barriers taken out.
- [ ] The QEMU suites that write FAT volumes pass on x86 and aarch64. (x86 passed.)

## Progress

2026-12-30, on `claude/000-KRN-0456-changes-reach-a-fat-volume-in-order`:

- `tests/fat_host.rs`: two tests, all 23 pass in 2.2 s. `main`'s `fat.rs` fails both. Each of the five barriers taken out alone fails both, and the message names the change it belongs to.
- **When a cut leaves the FAT copies different, each copy is sound by itself**: `check` run on the second copy finds nothing a write could spread, at every such cut of every change. MOB's 100005-MOB-0095 can tell a cut flush from damage by that.

2026-12-30, with 000-KRN-0457 and 100005-KRN-0459 part 1 in one build (ecc7cd048a, x86_64, QEMU 8.2.2 under TCG, 4 CPUs, this session's container): the whole USB image test and the suites `vfs`, `disk`, `power`, `updater` and `shell` pass, 58 checks in the suites. aarch64 has not run.

## Related

[000-KRN-0215](../issues-done/000-KRN-0215-a-dirty-volume-is-checked-before-it-is-written.done), [000-KRN-0212](../issues-done/000-KRN-0212-a-remove-rename-or-new-directory-reaches-the-disk.done), [175-KRN-0049](../issues-done/175-KRN-0049-fat-clean-only-after-a-good-flush.done).
