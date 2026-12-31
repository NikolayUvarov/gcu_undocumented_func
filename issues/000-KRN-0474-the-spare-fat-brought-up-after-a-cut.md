# 000-KRN-0474 — The second FAT is brought up to the first after a power cut

**Type:** `vfs_server` · **Owner:** `KRN` · **Priority:** P3 · **Status:** made (2026-12-31), waits for the round after 2026-12-31's · **Blocked by:** — · **Roadmap:** storage · **Constitution:** MC-4.8, MC-6.6, MC-12.3

## Problem

ASR's remark of 2026-12-31, from its power-loss suite (351-ASR-0005). A change of the allocation table goes to the first copy, then to the second. When the power goes between the two, the second copy keeps the old entry, and it stays behind for good: `set_fat_bytes` changes its few bytes in each copy's own sector, so a later change in that sector carries the old entries along. `fsck.fat` says `FATs differ but appear to be intact`.

Nothing is harmed today: `vfs_server` reads the first copy only. What is lost is the second copy's use as a spare.

## Decision

**The mount check does it.** A volume left dirty is checked whole at its mount, before any write. When nothing in it could spread, each FAT sector in which a later copy differs from the first is then written from the first. The log says how many sectors and where they begin.

**Not by writing one sector to every copy,** as ASR proposed for each change. That is one read less, but a sector read wrong once would then reach both copies. The POCO C40's card gave such reads (100005-KRN-0465), and the second copy was right then. At the mount the first copy has just passed the whole check.

**A FAT32 volume that says one copy alone is in use** (byte 40, bit 7) is left as it is.

**The cost:** the later copies are read once more, at a mount after a cut only.

## Acceptance criteria

- [x] At every cut of the changes of 000-KRN-0456, on FAT16 and FAT32, the copies are equal after the mount check, and it wrote nothing but the later copy and the marks of the first sector.
- [x] With equal copies the check writes nothing.
- [x] In QEMU a boot volume whose second FAT is behind is brought up at the mount, and the log says so (x86-64 and aarch64).
- [ ] The `vfs` suites pass on x86-64 and aarch64 (aarch64's did, at fdba2b5afe, a tree with KRN's and UPD's other branches; 2026-12-31).

## Progress

2026-12-31, on `claude/000-KRN-0474-the-spare-fat-brought-up-after-a-cut`: `Volume::level_copies` in `vfs_server/src/fat.rs`. `tests/fat_host.rs`: 31 pass. With a cache of one sector, a third to a half of the cuts left the second copy behind; with 64 sectors, 2 to 3 of a hundred in long writes and about half in removes. `cut_rename_check` passes in QEMU 8.2.2 (x86-64, TCG, 4 CPUs, this session's container).

**Seen on the way:** OVMF's FAT driver writes the FAT in pages of 32 KiB from the first copy to both, so it brings up the pages it changes by itself.

## Related

[000-KRN-0456](000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.md), [000-KRN-0457](000-KRN-0457-a-move-cut-short-keeps-the-file-under-one-name.md), [100005-KRN-0465](100005-KRN-0465-a-fat-sector-looked-at-before-it-is-written.md), 351-ASR-0005.
