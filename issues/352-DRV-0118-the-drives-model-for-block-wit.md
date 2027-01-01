# 352-DRV-0118 — The drive's model as it names itself, kept by each block driver for `block.wit` 2.1

**Type:** drivers (`ata`, `ahci`, `nvme`, `usb_storage`) · **Owner:** `DRV` · **Priority:** P3 · **Status:** in progress (2026-12-31: made, shown on the host and in QEMU, the suites passed; a machine with two drives of one size left) · **Blocked by:** — (`block.wit` 2.1 is in `main` since round 185, [352-KRN-0294](../issues-done/352-KRN-0294-block-wit-2-1-the-drives-model.done)) · **Main task:** [352](352-installable-media-for-pcs-and-arm-devices.md) · **Constitution:** MC-12.3, MC-12.4

## Problem

The installer's `disks` (`idl/install.wit` 1.0, [352-KRN-0269](../issues-done/352-KRN-0269-the-installer-service.done)) carries each disk's `model`. That way a person can tell two drives of one size on one bus apart. `block.wit` 2.0 carries no identity, so `model` is empty for every disk.

What the drivers do today:
- **`ata`** and **`ahci`** read IDENTIFY DEVICE at probe, keep the sector count, and drop the rest.
- **`nvme`** reads Identify Controller's MN into a local buffer, logs it (`CONTROLLER: … MODEL …`), and drops it.
- **`usb_storage`** sends no INQUIRY at all. It names a device by its USB vendor and product IDs only.
- **`virtio_blk`** has no model.

## Plan

KRN's split, as proposed on 2026-11-21:
- **KRN** adds the call to `block.wit` 2.1, the drive's model as it names itself, at most 40 bytes. `mind::block::serve` answers it from a `Driver` method that gives none by default.
- **DRV** fills that method. Each driver keeps its model from its probe and gives it as printable ASCII, with trailing spaces and NULs cut:
  - **`ata`** and **`ahci`:** IDENTIFY words 27 to 46, each word's two bytes swapped as ATA stores them.
  - **`nvme`:** Identify Controller bytes 24 to 63 (MN), already read for the log.
  - **`usb_storage`:** a standard INQUIRY (36 bytes) at attach, vendor bytes 8 to 15 and product bytes 16 to 31, joined by one space. A refused INQUIRY leaves the model empty and the device in use, and is said once.
  - **`virtio_blk`:** empty, unless the device offers `VIRTIO_BLK_F_ID` (a later step).

## Acceptance criteria

- [x] Host cases for each driver's decoding:
  - ATA's swapped words;
  - NVMe's MN padded with spaces and with NULs;
  - INQUIRY's vendor and product;
  - a refused INQUIRY.
- [x] QEMU, x86: `install`'s disk list shows the models QEMU's emulated drives give: an IDE and an AHCI disk, an NVMe disk, and a USB stick.
- [x] The `iso` suite on both architectures, the groups that use the four drivers, and all host tests (2026-12-31, LEG9; the groups are named in 000-DRV-0174's resolution). On aarch64 `install` lists the IDE and AHCI disks in the other order.
- [ ] On a machine with two drives of one size (MC-12.1): the models tell them apart.

## Progress

**2026-12-31, on `claude/352-DRV-0118-the-drives-model`** (it stands on [000-DRV-0179](../issues-done/000-DRV-0179-the-disk-the-system-was-started-from-is-the-one-served.done) with 0180, and on [000-DRV-0174](../issues-done/000-DRV-0174-a-late-answer-is-never-the-next-commands.done), which change the same drivers):
- **`ata`, `ahci`:** `ahci/src/model.rs`, shared by both, takes IDENTIFY words 27 to 46, each word's high byte first.
- **`nvme`:** Identify Controller's bytes 24 to 63, kept from the answer the log line is made of.
- **`usb_storage`:** a standard INQUIRY (36 bytes) once, to the disk it took, before MODE SENSE (`usb_storage/src/inquiry.rs`). Vendor and product are joined by one space, and one of the two alone stands without it. A refused INQUIRY, one not answered and one cut before the product's end leave the model empty; the first two are said in the log, with the sense.
- **`sunxi_mmc`** already gives its card's model. `virtio_blk` still gives none.
- **Host test:** `tests/drive_model_host.rs`, four cases, each through `shown_model` as `mind::block::serve` shows it.
- **QEMU:** `drive_models_check` in the `iso` suite: the live system with two blank disks of 512 MiB, the PC's IDE one and one on AHCI, NVMe or USB in turn. Run alone on x86 it passes: `ATA QEMU HARDDISK`, `AHCI MIND TEST SATA DISK` (the name QEMU was given), `NVME QEMU NVMe Ctrl`, `USB QEMU QEMU HARDDISK`.

**Found by that check, not the drivers':** with all four disks at once only the first two were listed. `init` gives `vfs_server` at most three whole disks (`BLOCK_DEVICES`), the live volume in memory is one, and a driver that runs with no disk takes one as well. On QEMU's `q35` (a SATA controller with no disk), started from a USB stick with one blank NVMe disk, `install` says `THE INSTALLER LISTS NO DISK`: `ata` and `ahci`, both without a disk, had the two places. Told to KRN on 2026-12-31 on `internal-dev-messages`.

**2027-01-01:** 352-KRN-0473 is in `main`, so `drive_models_check` takes its four disks at once. The `iso` suite passes with it on x86-64 (LEG9); `install` lists `ATA QEMU HARDDISK`, `AHCI MIND TEST SATA DISK`, `NVME QEMU NVMe Ctrl` and `USB QEMU QEMU HARDDISK`. On aarch64 not run yet.

## Related

- [352-KRN-0269](../issues-done/352-KRN-0269-the-installer-service.done) (the installer service), [requests-DRV.md](requests-DRV.md) (the request).
