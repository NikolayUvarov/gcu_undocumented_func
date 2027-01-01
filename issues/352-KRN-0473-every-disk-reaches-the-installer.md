# 352-KRN-0473 — Every disk a driver serves reaches the installer on a live boot

**Type:** kernel services · **Owner:** `KRN` · **Priority:** P1 · **Status:** made (2026-12-31), waits for the round after 2026-12-31's · **Blocked by:** — · **Main task:** 352 · **Constitution:** MC-2.4, MC-6.8, MC-12.3

## Problem

DRV's finding of 2026-12-30, met with 352-DRV-0118. On a live boot `init` gives `vfs_server` every disk whole, at most three (`BLOCK_DEVICES`), in the order of its list of drivers. The live volume in memory takes the first place. A driver that runs and has no disk takes one as well. The disks of later drivers are not given, and no line of the log says so.

In QEMU 8.2.2 (x86-64, 2 CPUs, main 86d6a33c15 with DRV's branch):

| Machine, started from the ISO | Who had the places | `install` says |
|---|---|---|
| `q35`, from a USB stick, one blank NVMe disk | `ramdisk#2`, `ata` and `ahci` with no disk | `THE INSTALLER LISTS NO DISK` |
| `pc`, the same | `ramdisk#2`, `ata` with no disk, `usb_storage` | the USB stick alone, refused as the live medium |
| `pc`, from a CD-ROM, blank IDE, AHCI, NVMe and USB disks | `ramdisk#2`, `ata`, `ahci` | the IDE and the AHCI disk |

A PC with SATA ports and an NVMe disk is the first row, so `install` would offer nothing there. No real PC was tried.

## Plan

1. **A disk that answers goes before a driver with none.** `init` asks each driver for its disk before it gives the places.
2. **Whole disks past the third** take the slots left of those for partitions (`SLOT_VFS_PARTS_FIRST`, six). On a live boot all six are free. The word `whole` in `vfs_server`'s arguments says which slots these are. Three and six are nine, as many as there are block drivers in the list.
3. **A disk with no place left is named** in `init`'s log.

No ABI change and no change of an interface: the arguments are between `init` and `vfs_server`. Partitioned disks outside a live boot go by windows, as before.

## Acceptance criteria

- [x] In QEMU, on a live boot from the ISO with blank disks on IDE, AHCI, NVMe, USB and VirtIO at once, `install` lists all five (on aarch64's `virt` two VirtIO disks, AHCI, NVMe and USB).
- [x] The first row of the table: `install` lists the NVMe disk.
- [x] A disk without a partition table outside a live boot is still seen, and the suites with partitioned disks pass. The landing gate of round 264.
- [x] DRV's `drive_models_check` takes its four disks at once (2027-01-01, 352-DRV-0118).

## Progress — 2026-12-31

On `claude/352-KRN-0473-every-disk-reaches-the-installer`:

- **`init`** asks each driver for its disk before it gives the places, so a driver without one takes none. Whole disks past the third go into the free places for partitions, with the word `whole` in `vfs_server`'s arguments. A disk with no place left is named in the log.
- **`vfs_server`** takes those places as whole disks.
- **The check,** `installer_disks_check` in the `iso` suite: the two machines of the first two criteria. It asks for exactly these disks by their sizes in `vfs_server`'s log and in `install`'s list.
- **Passed,** the whole `iso` suite in QEMU 8.2.2 (TCG, 4 CPUs, this session's container): x86-64 at 636fc07fde, aarch64 at fdba2b5afe, a tree with KRN's and UPD's other branches.

No real PC was tried.

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: DRV's `drive_models_check` still takes its disks two at a time.

## Related

352-UPD-0048 (the installer), 352-DRV-0118 (the disks by name), 307-KRN-0229 (windows).
