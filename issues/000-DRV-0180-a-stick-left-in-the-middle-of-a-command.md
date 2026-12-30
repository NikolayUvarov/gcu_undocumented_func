# 000-DRV-0180 — `usb_storage` started again finds the stick its last instance left in the middle of a command

**Type:** driver, defect · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31: made and shown in QEMU; the full suites left) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.4, MC-6.6, MC-12.1

Found by the check of [000-DRV-0179](000-DRV-0179-the-disk-the-system-was-started-from-is-the-one-served.md), in one run of three.

## Problem

A Bulk-Only device expects a command, its data and its status in turn. When `usb_storage` is killed or fails between them, `init` starts it again, and the new instance sends a command to a device that still waits to move the last one's data. QEMU's device stalls it. The driver took that for a device without a medium:

```
[USB] STORAGE: 46F4:0001 HAS NO MEDIUM OR IS NOT READY; THE NEXT DEVICE
[USB] NO MASS STORAGE DEVICE
```

Every later instance found the device in the same state, so **the system lost the stick it runs from until a reboot**. The restart that is to recover a driver (MC-6.4) did not recover this one. In QEMU 8.2.2 it happened at each kill made while the system's log was being saved, three of three, with the driver of main 86d6a33c1. The driver already reset a device that missed a transfer *while it ran* ([211-DRV-0053](211-DRV-0053-a-usb-disk-that-missed-a-transfer-comes-back.md)), but not one it finds at its start.

## What was done

A device that does not answer its first command gets a Bulk-Only Mass Storage Reset (the class request FFh, which the driver already used while it ran) and is asked again, once. `usb_host` clears the halt of an endpoint that stalled. A device that is gone refuses the request, and nothing more is asked of it.

`ata` had the same defect; it is mended in 000-DRV-0174's branch. `nvme` and `virtio_blk` reset their device at every start, and `ahci` stops its port. For `ahci` this could not be shown in QEMU, which itself ends when the port is stopped in a held-back read.

## Acceptance criteria

- [x] **QEMU, x86:** `tests/usb_image_smoke.py`, `other_stick_check`: the driver is killed once with nothing asked of the stick and twice in the middle of a command (the disk held to 3 requests a second through QMP). Each time the stick is found again and a file on it is read. The driver of main loses it.
- [ ] The same on aarch64, the groups that use the driver, and all host tests.
- [ ] A real stick: the driver killed on a machine that runs from USB while files are written. Not shown yet: QEMU's device is not a stick (MC-12.1).

## Related

[000-DRV-0179](000-DRV-0179-the-disk-the-system-was-started-from-is-the-one-served.md), 000-DRV-0174, [211-DRV-0053](211-DRV-0053-a-usb-disk-that-missed-a-transfer-comes-back.md), [000-DRV-0058](000-DRV-0058-usb-storage-reports-a-device-that-came-back.md).
