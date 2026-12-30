# 000-DRV-0179 — `usb_storage` and `ahci` serve the disk the system was started from, not the first they find

**Type:** driver, defect · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31: made and shown in QEMU; the full suites left) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.4, MC-12.1, MC-12.3

Serves the main case of [211-DRV-0002](211-DRV-0002-ahci-every-port.md).

## Problem

Both drivers served the first disk they found and looked no further:

- `usb_storage`: the first mass storage interface with a medium, in the order `usb_host` has set the devices up;
- `ahci`: the lowest port with an ATA disk.

With a second stick, or a second SATA disk on a lower port, that may be another disk than the one the machine was started from. `vfs_server` then says `THE BOOT VOLUME (…) IS ON NO BLOCK DEVICE: NONE MOUNTED` and the system runs without its files. **Shown** in QEMU 8.2.2 with the drivers of main 86d6a33c1: a second disk of the same layout on the port before the boot disk's was served in both cases.

## What was done

- **`libmind/src/partition.rs`: `boot_disk`** (KRN's leave: `DRV/2026-12-30T2242Z-KRN-yes-to-partition-boot-disk.md` on `internal-dev-messages`). A disk is the one the system was started from when its table has a partition at the start and of the size the firmware named, under the firmware's signature: GPT's GUID of that partition, or the MBR disk's 4 bytes.
- **The two drivers** go through the disks they can see and take the one that answers to `BootInfo`'s boot volume. If none does, they take the first, as before: the system came from another bus.
- **`usb_storage`** does not settle on the first disk while another may still be being set up (a stick behind a hub): it waits until no new device has come for 2 s. On a machine started from another bus a stick is therefore served 2 s later than before; that is the time the driver already took to say that there is none.
- **After a restart** the choice is the same, since it depends on the disk's table alone.
- **The log** says which disk was taken and by what:

| Line's end | Meaning |
|---|---|
| `, THE DISK THE SYSTEM WAS STARTED FROM` | found by its table |
| `, THE FIRST: NO USB DISK IS THE ONE THE SYSTEM WAS STARTED FROM` (for `ahci`: `NO DISK OF THIS CONTROLLER`) | none holds the boot volume |
| `, THE FIRST: THE FIRMWARE NAMED NO PARTITION THE SYSTEM WAS STARTED FROM` | nothing to go by: a disk that is one FAT volume without a table, or a live boot |

Each disk passed over has a line of its own.

**Two sticks written from one image cannot be told apart this way.** Images of MIND Core have the same disk signature and layout, so the first of the two is taken. If it holds another build, `vfs_server` refuses it by the manifest the bootloader verified, and no volume is mounted; it does not run from the wrong stick.

Not done here: serving every disk of a controller, each as its own block client, and an instance per controller. Both need `init` and stay in 211-DRV-0002.

## Acceptance criteria

- [x] **Host:** `tests/partition_host.rs`, `the_boot_disk_is_known_by_its_signature_and_its_partitions_place`: another signature, start or size, GPT's GUID, a blank disk, and a disk without a table, with which no disk is the one.
- [x] **QEMU, x86, SATA:** the `ahci` suite now runs with another disk of the same layout on port 0 and the boot disk on port 1; files read and written, before and after the driver is killed. The driver of main fails it.
- [x] **QEMU, x86, USB:** `tests/usb_image_smoke.py`, `other_stick_check`: the same with two sticks, and the other's SHA-256 unchanged. The driver of main fails it.
- [x] **Started from another bus:** the first disk is served and the log says so (`other_stick_check` for USB, `store_partition_disk_check` for SATA).
- [ ] The USB image's check on aarch64, the groups that use the two drivers, and all host tests.

## Related

[000-DRV-0180](000-DRV-0180-a-stick-left-in-the-middle-of-a-command.md) (found by this issue's check), [211-DRV-0002](211-DRV-0002-ahci-every-port.md), [211-KRN-0012](../issues-done/211-KRN-0012-boot-volume-identity.done), [211-DRV-0035](211-DRV-0035-superspeed-hubs.md).
