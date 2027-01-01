# 000-KRN-0494 — A new file's entry waits for its chain

**Type:** `vfs_server` · **Owner:** `KRN` (written by DRV) · **Priority:** P1 · **Status:** in progress (2027-01-01) · **Blocked by:** — · **Roadmap:** storage · **Constitution:** MC-4.8, MC-6.6, MC-9.3, MC-12.3

**Found by:** DRV, by the `powerloss` suite on the stack of branches for round 265 (2027-01-01)

## Problem

- **When a new file gets its first cluster**, `Volume::write` marks it in the FAT and then writes the entry that names it, with no flush in between.
- **A drive may take the sectors since its last flush in any order.** After a power loss the entry may be there and the mark not: a chain into a free cluster.
- **The mount check then holds the volume** read-only until another system repairs it. On the boot volume no update can be finished any more, and `data/` and the log take nothing.
- [000-KRN-0456](../issues-done/000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.done) keeps the order of such steps, but counted this one as kept by the cache, which writes in LBA order, the FAT first.

The `powerloss` suite boots one cut with such a loss, "a third of the release staged, some writes since the last flush lost". On the stack for round 265 (6673e7a500) it failed in three of four runs: the old slot booted, the volume was held, and the update was not finished in 900 s. Which write that cut falls on depends on the sizes of the release's files.

| Write log of an update, every 60th write, two throws | Cuts that hold the volume |
|---|---|
| `main` c0312e75d1, aarch64 | 7 of 434 |
| 6673e7a500, x86-64 | 12 of 498 |
| 6673e7a500, aarch64, two runs | 17 of 482, 21 of 474 |

`main`'s own `powerloss` group passed at c0312e75d1 (aarch64): its one such cut fell on another write.

## Plan

- **A flush before an entry names a file's first cluster** (`Volume::named` in `vfs_server/src/fat.rs`), in `write` and where `truncate` makes a file longer.
- **A flush after a directory's new end mark** when the mark lies in the next sector (`Volume::end_after`, KRN's remark). Without it, old entries behind the former end can be read as entries. Only a directory another system wrote has them.
- **Nothing for an entry whose size is ahead of its chain**, or behind it: no later write could spread that damage.

**Cost:** one flush more for each new file that gets bytes.

**What it does not do:** repair a volume already held; order anything on a drive that breaks the order across a flush it answered.

## Acceptance criteria

- [x] Host: every change of 000-KRN-0456's test, two more (a file made longer, a name added before old entries) and 000-KRN-0457's renames, each cut with every sector since the last flush there or not. FAT16 with a cache of 1, 3 and 64 sectors, three throws a cut; FAT32 with 64, one throw. None holds the volume, and a renamed file keeps one name.
- [x] The same test fails with `main`'s `fat.rs`.
- [x] Each flush taken out alone fails it, those of 0456 and 0457 included, but for one (see Progress).
- [x] The `powerloss` suite passes on x86-64 and aarch64 on the tree where it failed, and no cut of its write logs holds the volume.
- [x] The cost is measured.
- [ ] The groups on both architectures: power lost during an update, files and block writes, the updater.

## Progress

2027-01-01, on `claude/000-KRN-0494-a-new-files-entry-waits-for-its-chain`:

- **`main`'s `fat.rs` in the new test,** cuts that hold the volume:

| Change | FAT16, 1 sector | FAT16, 64 sectors | FAT32, 64 sectors |
|---|---|---|---|
| new files | 6 of 13104 | 1032 of 4544 | 352 of 2300 |
| a rewrite | 18 of 9264 | 0 of 1672 | 0 of 868 |
| a name before old entries | 0 of 84 | 3 of 72 | 3 of 42 |

- **The ten flushes, each taken out alone:** nine fail the test. The tenth, after the mount check has brought the second FAT up (`level_copies`), is missed by nothing: a copy still behind is brought up again at the next mount. It stays as it is.
- **The `powerloss` group** on 6673e7a500 with this `vfs_server`, QEMU 8.2.2 under TCG on LEG9: passed on both architectures, twice each, once without the second flush and once with both. In the write logs of the last runs 0 of 500 cuts (x86-64) and 0 of 476 (aarch64) hold the volume.

**What it costs to stage a release:**

| | Files | Flushes before | After |
|---|---|---|---|
| x86-64 | 167 | 565 | 734 |
| aarch64 | 183 | 617 | 802 |

- **One flush** after a write of 4 KiB took about 0.2 ms on the Orange Pi 4 Pro's NVMe drive (HYV128X3, under Ubuntu, `O_DIRECT` and `fdatasync`; medians of 500: 68 µs without it, 244 to 282 with it). So a release takes about 0.04 s more there.
- **The time of staging in QEMU** says nothing: the runs had 71 to 528 s, by what else the machine did.
- **Not measured:** an SD card, where a flush costs the most. The board's own boot volume takes no write under MIND Core, so nothing was timed there.

## Related

[000-KRN-0456](../issues-done/000-KRN-0456-a-change-cut-short-leaves-no-entry-on-free-clusters.done), [000-KRN-0215](../issues-done/000-KRN-0215-a-dirty-volume-is-checked-before-it-is-written.done), [351-ASR-0005](../issues-done/351-ASR-0005-power-loss-during-update.done), [knowledge/63](../knowledge/63-a-fat-volume-and-a-power-cut.md)
