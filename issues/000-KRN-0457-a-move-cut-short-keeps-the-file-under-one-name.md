# 000-KRN-0457 — A move or rename cut short by a power loss keeps the file, under one name

**Type:** `vfs_server` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30: made; x86 passed, aarch64 to run) · **Blocked by:** — · **Roadmap:** storage · **Constitution:** MC-4.8, MC-6.6

**Found by:** KRN, measuring [000-KRN-0456](000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.md)

## Problem

A rename writes the new entry, then marks the old one free. When the two lie in different sectors, the flush writes them in LBA order, and a power loss in between leaves one of two states:

- **The new sector is the lower one: both names.** They share the clusters, a cross-link, so the mount check holds the volume read-only.
- **The old sector is the lower one: neither name.** The file is gone. Its clusters are lost space.

Measured on the host, three files moved into a directory and three out of one, FAT16, cache of 64 sectors: 3 of 18 cuts lose the name on the way in, 3 of 18 hold the volume on the way out. FAT32: 3 of 21 each. A rename inside one directory does the same once the directory is longer than a sector.

Programs that write a file under a second name and then rename it, such as the link's `put`, pass through this at every file.

## Plan

1. **Never lose the file:** a flush between the new entry and the end of the old one. Then a cut leaves both names.
2. **Both names are one known state, not damage.** Two entries with the same first cluster, size and dates are a rename cut short. Decided on 2026-12-30:
   - **The mount drops one of the two names and writes that itself.** A rename that was never answered may end under either name, and only a name goes, no data. It does so only when that pair is all the damage there is; any other cross-link still holds the volume (0215).
   - **Which one goes:** of a directory, the name in the directory its `..` does not name; else a name that has lost its long part, as an entry half removed has; else the one found later.
   - The log names both.

## Acceptance criteria

- [x] At every cut of a move or rename, on FAT16 and FAT32, the file is found whole under one of its names.
- [x] No such cut leaves the volume held.
- [x] A cross-link of any other kind still holds it.

## Progress

**2026-12-30, branch `claude/000-KRN-0457-a-move-cut-short-keeps-one-name`** (on 000-KRN-0456 and 100005-KRN-0459):

- **`rename`:** the new entry, a flush, a moved directory's `..`, a flush, then the old entry goes. Two entries in one sector need no flush.
- **`link`:** a new entry is written whole at once. Before, it was on the medium as an empty file for a moment, so a cut there left an empty file under the new name beside the old one.
- **`check_at_mount`:** `drop_twin`, as decided above.
- **Host tests:** seven kinds of rename, on FAT16 with a cache of 1, 3 and 64 sectors and on FAT32, cut after every sector, and cut again after every sector the mount check writes. Each part of the change taken out alone fails them.
- **QEMU, x86:** the `vfs` suite's `cut_rename_check` passes. With the `vfs_server` before this change the same volume is held read-only.
- **An empty file** renamed has no clusters, so a cut leaves both names as two empty files. Nothing is held or lost.
