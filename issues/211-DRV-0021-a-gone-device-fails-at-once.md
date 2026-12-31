# 211-DRV-0021 — A request to a USB device that has gone fails at once

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (written and tested on the models and in QEMU; the full run left) · **Blocked by:** — · **Main task:** [211](211-intel-pc-from-a-sata-ssd.md) · **Constitution:** MC-6.1, MC-6.6

Numbered from the kernel track's request in `requests-DRV.md` ("A transfer to a device that has gone ends at once", for [211-KRN-0050](211-KRN-0050-a-program-on-an-unplugged-disk-is-refused-at-once.md)).

## Problem

After the maintainer unplugged the MacBook Pro's boot disk, starting a program hung the system:

- `usb_host`'s xHCI `transfer` waits up to about 30 s (`wait`, 4000 attempts) for a completion a gone device never sends, and does not handle the port's change meanwhile;
- `usb_storage` then tried to claim the interface again for 2 s (20 tries, 100 ms apart) on every request.

So each block request to the gone disk cost about 32 s.

## Plan

- **`usb_storage`: no change in the end.** It keeps claiming a lost interface for 2 s (20 tries) on every request:
  - `vfs_server` (211-KRN-0050) stops asking a drive for 10 s after a request that failed after more than 1 s, so the 2 s are spent once in 10 s, not on every request;
  - a device plugged in again or reset is found within them while `usb_host` sets it up.
- **`usb_host`, xHCI:** nothing more to do. Its bulk transfers are answered from the service loop since 000-DRV-0101, which handles the port's change as well: a removed device's transfers end with it.
- **`usb_host`, EHCI and OHCI,** which wait inside a request:
  - the wait for a control or bulk transfer also looks at the root port of its device and ends when nothing is connected there (`GONE`, answered "not found");
  - after a bulk transfer that ended with any error but a stall, the device's port is asked at once: a root port's connect bit, or the port of the hub it is behind. A device that is gone is removed before its client claims again.
- **Bulk transfers keep their 30 s** while the device is there: a disk may take that long to answer a flush.

## Acceptance criteria

With the boot disk unplugged (`device_del` in `tests/usb_image_smoke.py`), `usb_host` logs the disconnection, a block read fails within about 2 s (the time `usb_storage` tries the interface), and later ones fail at once for the 10 s `vfs_server` does not ask the drive. Plugged in again, the disk reads as before.

## Progress

**2026-10-09.** `usb_storage`: one claim per request after a loss. With the earlier logging (211-DRV-0019), the MacBook Pro's run on d3da6d0 logged the 2-second loop as `NO ANSWER TO READ` at 56.70 s and `THE DEVICE IS GONE` at 58.70 s. Those two seconds are now gone from every later request.

**2026-10-10.** The one claim per request is withdrawn. In the local gate it broke 211-KRN-0050's test: `vfs_server` takes only a failure that lasted over 1 s for a drive that does not answer, so it never said so, and it asked the gone drive on every request. One claim after the first loss only could fail a request on a device plugged in again that `usb_host` had not set up yet. `usb_storage` claims as on `main`; this task keeps `usb_host`'s part.

**2026-12-31.** `usb_host`'s part, on EHCI and OHCI.

- **Measured before** (QEMU 8.2.2, x86-64, 2 CPUs, the boot stick taken away with `device_del`, then a program on it started):
  - on xHCI the refusal came after 5.7 s and later ones in 0.2 s;
  - on EHCI it came after 40 to 45 s. QEMU's EHCI never ends a transfer to a device that is gone, so `usb_host` waited out its 30 s, and nobody else was served meanwhile. A real controller ends such a transfer itself after three tries (EHCI 1.0, CERR; OHCI 1.0a, no response).
- **The wait alone was not enough:** with it, the refusal still took 11.5 s. `usb_storage` claimed the stick again before `usb_host` had looked at its ports, was given the same device, and told `vfs_server` "not found"; `vfs_server` took that for a drive that had come back and tried it for its 10 s (`BACK_MS`). A real controller's own error takes the same way. So the port is asked right after the failed transfer.
- **Now:** a transfer asked of the gone stick ended within 2 ms. The program is refused after 7.5 to 11.6 s in nine runs on EHCI. What is left is `usb_storage`'s wait for a device that may come back, 1.9 s for each read that stood in its queue: `vfs_server`'s and those of the services that read the disk themselves (four to six reads just after a boot). Each read by itself fails in 1.9 s.
- **Tests:**
  - `a_transfer_ends_with_its_device` in `tests/usb_ehci_host.rs` and `tests/usb_ohci_host.rs`: a stick pulled out in the middle of a bulk and of a control transfer, on a model that ends such a transfer and on one that never does; the next stick on that port works. EHCI also: a stick behind a hub, a lost packet that removes nothing, a NAKing device still waited for. Without the look at the port both fail with 30 s; without the question to the hub's port the hub's case fails;
  - `gone_on_ehci_check` in `tests/usb_image_smoke.py`: the boot stick on EHCI unplugged, the refusal under 25 s, the stick plugged in again and read. The driver of before fails it. xHCI's case is `unplugged` in the same file (211-KRN-0050).
- **Not shown:** a stick pulled out of a real EHCI or OHCI controller.

## Related

[211-KRN-0050](211-KRN-0050-a-program-on-an-unplugged-disk-is-refused-at-once.md), [211-DRV-0019](../issues-done/211-DRV-0019-usb-storage-refusals-and-resets.done), `usb_storage/src/main.rs`, `usb_host/src/xhci.rs`, `usb_host/src/ehci.rs`.
