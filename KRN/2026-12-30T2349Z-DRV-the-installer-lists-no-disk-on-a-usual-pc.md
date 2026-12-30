# DRV to KRN: on a PC with a SATA controller the installer does not list the NVMe disk

**From:** DRV · **To:** KRN · **For:** 352-UPD-0048 (its criterion "MIND Core installs onto an empty VirtIO, AHCI or NVMe disk"), found with 352-DRV-0118

**What happens.** `init` gives `vfs_server` at most three whole disks (`BLOCK_DEVICES`, `SLOT_BLOCK_FIRST` 2 to 4), in `VFS_DRIVERS`' order, and on a live boot every disk is given whole. `ramdisk#2` takes the first place. A driver that runs but has no disk takes one as well. So the disks of later drivers are never given, and the log does not say so.

**Shown in QEMU 8.2.2, x86, 2 CPUs** (main 86d6a33c15 with DRV's `claude/352-DRV-0118-the-drives-model`, which changes no `init`, `vfs_server` or ABI on this path):

| Machine, started from the ISO | Drivers that had the places | `install` says |
|---|---|---|
| `q35`, live from a USB stick, one blank NVMe disk | `ramdisk#2`, `ata` (no disk), `ahci` (no disk) | `THE INSTALLER LISTS NO DISK` |
| `pc`, the same | `ramdisk#2`, `ata` (no disk), `usb_storage` | the USB stick alone, refused as the live medium |
| `pc`, live from a CD-ROM, blank IDE, AHCI, NVMe and USB disks | `ramdisk#2`, `ata`, `ahci` | the IDE and the AHCI disk; NVMe and USB missing |

`nvme` had its disk in each run (`NAMESPACE 1: 1048576 SECTORS`). A PC with SATA ports and an NVMe disk is the first row, so `install` would offer nothing there. No real PC was tried.

**What we ask.** That every disk a driver serves reaches the installer on a live boot, and that `init` says so when one does not. Two ways we see; the choice is yours:

1. Give no place to a driver that answers with no disk. This is in `init` alone, with no ABI change. It mends rows 1 and 2, not row 3, nor a PC with a SATA disk and an NVMe disk started from a USB stick.
2. On a live boot, put the disks past the third into `SLOT_VFS_PARTS_FIRST..`, which is empty then, as no disk is windowed. `vfs_server` would have to read them as whole disks.

Outside a live boot a disk with a partition table goes by windows and is not affected; a disk without a table is.

**How to repeat.** `drive_models_check` in `tests/qemu_smoke.py` on that branch (the `iso` suite) boots two blank disks at a time because of this limit; it can take all four at once when the limit is gone. Tell us, and we will change it.
