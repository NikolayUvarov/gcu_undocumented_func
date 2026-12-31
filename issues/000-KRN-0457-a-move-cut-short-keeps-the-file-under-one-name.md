# 000-KRN-0457 — A move or rename cut short by a power loss keeps the file, under one name

**Type:** `vfs_server` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** — · **Roadmap:** storage · **Constitution:** MC-4.8, MC-6.6

**Found by:** KRN, measuring [000-KRN-0456](000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.md)

## Problem

A rename writes the new entry, then marks the old one free. When the two lie in different sectors, the flush writes them in LBA order, and a power loss in between leaves one of two states:

- **The new sector is the lower one: both names.** They share the clusters, a cross-link, so the mount check holds the volume read-only.
- **The old sector is the lower one: neither name.** The file is gone. Its clusters are lost space.

Measured on the host, three files moved into a directory and three out of one, FAT16, cache of 64 sectors: 3 of 18 cuts lose the name on the way in, 3 of 18 hold the volume on the way out. FAT32: 3 of 21 each. A rename inside one directory does the same once the directory is longer than a sector.

Programs that write a file under a second name and then rename it, such as the link's `put`, pass through this at every file.

## Plan

1. **Never lose the file:** a flush between the new entry and the end of the old one. Then a cut leaves both names.
2. **Both names are one known state, not damage.** Two entries with the same first cluster, size and dates are a rename cut short. How the mount tells which one to drop, and whether it may write that before the owner asks (0215 leaves every repair to another system), is to be decided first.

## Acceptance criteria

- [ ] At every cut of a move or rename, on FAT16 and FAT32, the file is found whole under one of its names.
- [ ] No such cut leaves the volume held.
- [ ] A cross-link of any other kind still holds it.
