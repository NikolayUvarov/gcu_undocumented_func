# Errors injected into a QEMU disk, and what the firmware does to the disk before the system

**Source:** 100005-UPD-0070 and 000-KRN-0474, QEMU 8.2.2 (Ubuntu 24.04) and `qemu-io` of the same version, OVMF 2024.02-2ubuntu0.10, x86-64, 2026-12-31. QEMU's `qapi/block-core.json` at v8.2.2 (GPL-2.0-or-later) and EDK2's `FatPkg/EnhancedFatDxe` at edk2-stable202402 (BSD-2-Clause-Patent) were read; nothing was copied.

## A write refused on purpose

`blkdebug` in front of the image refuses chosen requests: `-drive file=blkdebug:RULES.conf:IMAGE,format=raw,…`.

    [inject-error]
    event = "write_aio"
    iotype = "write"
    errno = "5"
    sector = "124928"
    once = "on"

- **`iotype` has to be named.** `event` says when a rule becomes active, not which requests it refuses. Without `iotype` it refuses every kind of request that covers the sector. So after the first write anywhere on the disk, a mere read of the sector takes the refusal, and with `once` the rule is then gone. In `qemu-io`, with two such rules and `write 0 512`, `read 1M 512` twice, `write 1M 512` three times:

| | the two reads | the three writes |
|---|---|---|
| without `iotype` | both refused | all done |
| `iotype = "write"` | both done | two refused, the third done |

- **Two refusals in a row** are the same rule twice, each with `once`.
- **How it looked:** the loader read the boot record after it had written the other one, met both refusals itself, and the updater's write went through at the first try. The test then failed for a line that was never logged, and nothing in the log pointed at the disk.

## The firmware's own writes

A check that prepares a FAT volume and expects the system to find it so has to keep clear of what OVMF writes first. It keeps its variables in a file on the boot volume (`NvVars`) when it has no flash for them, and the loader writes files through its driver as well.

- **The FAT goes out in whole pages, to every copy.** The driver caches the FAT in pages of 8 or 32 KiB, and a changed page is written from its cache to each FAT copy. So a second copy that was behind the first is brought up wherever such a page lies: seen on a FAT16 volume with sector 58 of the second FAT made stale, while the changes were in sectors 0 and about 116. Sector 161, in a page nothing changed, stayed stale until the system's own mount.
- **File data** goes out in pages of up to 64 KiB (the same driver's data cache, by its source). A refusal meant for the system, on a sector near a file the loader writes, may be met by the firmware; the test keeps the two files more than 512 KiB apart.

## Not looked at

The same with AAVMF, whose variables QEMU's `virt` keeps in flash.

## Related

Holding a disk's answers back for some seconds, instead of refusing them, is in DRV's file 67 (000-DRV-0174), once it is in `main`.
