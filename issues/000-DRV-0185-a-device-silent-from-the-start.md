# 000-DRV-0185 — A USB device that never answers stops every other one while its port is tried

**Type:** driver (`usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: done and checked on x86; the whole `usb` suite on both architectures is left) · **Blocked by:** — · **Main task:** none · **Roadmap:** A · **Constitution:** MC-12.1

## Problem

`usb_host` sets a new device up itself and serves no client meanwhile. A device that answers no request, from the moment it is plugged in, had three tries at its port. Each waited USB 2.0's 5 s (9.2.6.1) for the device descriptor, and each began as soon as the one before it had failed: the 250 ms between scans were counted from the scan's beginning.

Every keyboard, disk and camera of the machine stood still for the whole time. Measured on LEG9 (QEMU 8.2.2, x86_64, TCG, a device made by `tests/usbredir_stub.py`): a key of another keyboard came after 16.8 s, alike on xHCI, EHCI and OHCI. A system started from a USB stick would lose its disk for as long.

Found next to [211-DRV-0008](211-DRV-0008-usb-mouse-on-real-hardware.md), where one interface of a working device is silent.

## Plan

- The first two tries at a root port wait about 1 s for each answer, the last one 5 s as before, on all four kinds of controller. USB 2.0 gives a device 500 ms for a standard request with data (9.2.6.4). The last try keeps 5 s for a device slower than that.
- The pause between scans is counted from the scan's end, so that the clients are served before the next try.

## Acceptance criteria

- [x] The other devices are served between the tries, and one wait at most is longer than 4 s, on xHCI, EHCI and OHCI in QEMU.
- [x] The port is tried three times and then left alone, and a device plugged in there afterwards is set up (EHCI, OHCI and DWC2 in their host models).
- [ ] The `usb` suite passes on x86 and aarch64.

## Progress

- **2026-12-31, done and measured** (LEG9, as above). While the port is tried, the slowest three keys take 5.5, 1.3 and 1.1 s, and every other one the harness's usual 0.1 s. Alike on the three controllers. With the driver as it was the check fails at 16.7 s.
  - `silent_device_check` in the `usb` suite.
  - `a_device_silent_from_the_start_is_waited_for_twice_a_second_then_five` in the host models of EHCI, OHCI and DWC2. With the driver as it was, each of the three tries takes 5.0 to 5.1 s there.
  - DWC2 has no other evidence: QEMU has no such controller in this setup.
- **What stays:**
  - The last try still holds the others for 5.5 s, once for each plug. Serving them in that time as well needs control requests that are deferred as bulk ones are ([000-DRV-0101](000-DRV-0101-usb-host-starts-bulk-transfers-and-answers-from-its-loop.md)).
- **Behind a hub** a device now has two tries, of about 1 s and 5 s, where it had one of 5 s ([000-DRV-0181](000-DRV-0181-a-real-stick-left-in-the-middle-of-a-command.md) needs the second). On the xHCI's hub in QEMU the slowest three keys take 5.5, 1.3 and 0.1 s.

## Related

[211-DRV-0008](211-DRV-0008-usb-mouse-on-real-hardware.md), [knowledge/70](../knowledge/70-usb-devices-made-in-python-for-qemu.md).
