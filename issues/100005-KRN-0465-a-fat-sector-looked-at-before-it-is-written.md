# 100005-KRN-0465 — A FAT sector looked at before it is written back

**Type:** `vfs_server` · **Owner:** `KRN` · **Priority:** P1 (the POCO C40) · **Status:** in progress (2026-12-30) · **Blocked by:** none · **Roadmap:** H / 100002, [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-4.8, MC-12.1

## Problem

STO's request of 2026-12-30, from [the POCO's FATs after A152](../docs/boards/poco-c40-retention.md#the-fats-after-a152-read-wrong-before-they-were-written-wrong-2026-12-30-sto). On the POCO's boot 203 the card gave other bytes for the first sector of both FATs and called the reads done. `set_clean` (`vfs_server/src/fat.rs`) changed entry 1 in what it had read and wrote the sector back to both, so the medium lost what it still held.

A change of a FAT entry is always a sector read, changed in two or four bytes and written whole. Nothing looks at the other 508.

## Plan

1. Before any copy of a FAT is written, the sector of every copy is read and looked at:
   - the first sector: entry 0 is the boot sector's media byte with every other bit set (`0xFFF8`; `0x0FFFFFF8` with the top four bits aside on FAT32; `0xFF8` on FAT12);
   - any sector of a FAT16 or FAT32: no entry names a cluster past the last.
2. A sector that fails is not written, nor is any copy of it. The change is refused as a drive's error, every later one as on a read-only device, and the log names the sector and why. A volume that had been marked dirty stays so, and the next mount checks it.
3. A search that finds fewer free clusters than were counted before holds the volume in the same way: the FAT read wrong now, or when it was counted. A volume that is truly full still answers `no-space`.

**What it does not do.** It does not make a card's reads right. It does not see a wrong sector whose entries could all be real: one of `0xFF` past the first reads as ends of chains, one of zeros as free clusters. It does not look at directory sectors or at data. A volume another system left with an entry past the last cluster, in a chain nothing reaches, was written before and is held now at the first change in that sector; the log says so.

## Acceptance criteria

- [x] In host tests, on FAT12, 16 and 32, with garbage, `0xFF` and zeros read for the first sector of the first or the second FAT: no FAT sector is written, the volume is held, and it is whole once read right again. The same for a later sector of FAT16 and 32.
- [x] Fewer free clusters found than counted hold the volume; a full one does not.
- [x] In QEMU, on x86-64, a boot volume whose FATs begin wrong: the first change refused and named in the log, files read, no sector changed.
- [ ] MOB's run on the POCO, with the card's status (100005-DRV-0162).

## Progress

**Made on `claude/100005-KRN-0465-a-fat-sector-looked-at-before-it-is-written`, 2026-12-30,** over 000-KRN-0457's branch, whose power-cut tests cover the same code. Tested (MC-12.1), in the session's container:

- **Host,** `tests/fat_host.rs`: 30 passed. The three new cases fail with the looks taken out and pass with them. The power-cut and random-operation cases are as before.
- **QEMU x86-64** (TCG, 4 CPUs, an image of 2026-12-30 06:06 UTC with this `vfs_server`): `wrong_fat_check`, `dirty_volume_check` and `cut_rename_check` passed. The medium itself began wrong there, since QEMU has no way to give other bytes for a read; only the host tests have a device that does.
- **What it costs:** 0.3 microseconds a cluster written, on a host: 37.5 MiB in clusters of 1 KiB took 24.8 ms with the looks and 12.6 without, in memory.

aarch64 has not run it yet. The POCO has not either.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). It stays open for MOB's run on the POCO.

## Related

100005-STO-0066, 100005-MOB-0092, [100005-KRN-0459](100005-KRN-0459-a-phone-turned-off-on-low-charge.md), 000-KRN-0457 (the mount's check).
