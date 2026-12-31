# 69 — The boot disk's writes logged in QEMU, to rebuild it as a power cut leaves it

**Revision:** 2026-12-31, on `main` 61057e781a. **Track:** `ASR`. **Why:** 351-ASR-0005 asks what an update leaves when the power goes at any moment. Killing QEMU at chosen moments shows a few of them; a log of every write shows all. [docs/assurance/update-power-loss.md](../docs/assurance/update-power-loss.md) says what is tested with it; this file, how the tool behaves and what the log showed about others.

**Configuration:** QEMU 8.2.2 under TCG on LEG9 (WSL2, Ubuntu 24.04), OVMF from Ubuntu's `ovmf` package given with `-bios`, a raw FAT16 image of 320 MiB with two slots, `qemu64` with 4 CPUs.

## 1. The log

- **The drive** is wrapped in QEMU's `blklogwrites` driver:
  `driver=raw,file.driver=blklogwrites,file.file.driver=file,file.file.filename=IMAGE,file.log.driver=file,file.log.filename=LOG`. The log must exist, and an empty file is enough.
- **The format** is that of Linux's `dm-log-writes`:
  - sector 0 is the superblock: magic `0x6a736677736872`, version 1, the number of entries, the sector's size;
  - then each entry: a sector that begins with four 64-bit words (the first sector, the number of sectors, the flags, the length of the entry's own data), and after it the data written;
  - the flags are 1 for a flush, 2 for a write forced to the medium (FUA), 4 for a discard, 8 for a mark. A flush is an entry of its own with no data.
- **The superblock's count is not to be trusted** while QEMU runs or after it was killed: it is brought up to date only now and then. Reading on until a header of zeros or the file's end finds every entry (`tests/power_loss.py`).
- **The cost:** 18 469 entries and 73 MiB for one update of 158 files. The update took 41 s with the log. How long it takes without it was not measured.

## 2. What the log showed

- **OVMF sends no flush to a SATA disk; to an NVMe disk it does.** MIND Core's loader writes the count of a trial's tries with `EFI_FILE_PROTOCOL.Write` and then calls `Flush`, which returned no error. In the log the first flush after that write is the kernel's, nine entries later (entry 18446, next flush 18455). So on this firmware a cut early in a trial may lose the count, and the trial then gets its try again. Nothing else rests on it: the kernel's flush comes before the confirmation. With the same image on `-device nvme` the flush is the next entry after the write (18389, 18390). Other firmware was not looked at. What else OVMF writes to the volume, and in which pages, is in [68](68-errors-injected-into-a-qemu-disk.md).
- **OVMF given with `-bios` writes to the volume at every boot.** It keeps its variables in a file `NvVars` there. It writes both allocation tables and the root directory back in blocks of 64 KiB, with the bytes they had, and sets the archive bit and the times of a directory entry it passes through. A check that compares whole sectors therefore finds changes where nothing a file needs has changed; the names, first clusters, sizes and the directory and volume bits are what to compare. Firmware in flash (`-drive if=pflash`) was not tried.
- **The record of 512 bytes is written by OVMF inside a block of 64 KiB,** so "a cut in the middle of the record" is computed from the record's place in the write, not from the write's half.
- **A cut between the two copies of the allocation table leaves the second behind for good.** `vfs_server` changes each copy's own sector, so later changes there do not mend it. After a cut at a third of the staging, 2 and 3 entries differed at the end (NVMe, AHCI), all of one file of the new slot. The first copy, the only one read, was right. It was the same on aarch64's VirtIO disk (2 entries). 000-KRN-0474 brings the second copy up at the next mount.

## 3. What did not work

- **Comparing directory entries whole** reported 21 changes in the running slot's way, all of them the firmware's times and archive bit.
- **Asking `fsck.fat` for silence** after a cut: clusters taken for a file that was never entered in a directory stay taken. That is lost room, and `fsck.fat -n` reports it as `Reclaimed N unused clusters`.
- **A second release that differs little from the first** tests little: the updater keeps the files the slot holds already, and the second update made 308 writes, against 18 469 of the first. The suite's release 7 therefore differs in every program. It makes 1681: each file is written over in the clusters it has, so the table hardly changes.
