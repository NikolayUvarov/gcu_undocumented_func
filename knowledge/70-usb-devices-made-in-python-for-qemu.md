# USB devices made in Python for QEMU, and how long a request may take

Learned in 205-DRV-0170, [211-DRV-0008](../issues-done/211-DRV-0008-usb-mouse-on-real-hardware.done) and 000-DRV-0185, 2026-12-30 and 2026-12-31; the camera in 158-DRV-0203, 2027-01-01. Everything measured here was measured on LEG9 with QEMU 8.2.2, x86_64 under TCG, 4 CPUs (MC-12.1). It says nothing of a real device.

## A device of our own behind `usb-redir`

QEMU's devices never fail their setup, never stall a class request and never fall silent. A device that does is written as a small program: QEMU's `usb-redir` passes every request of the guest to a socket, and the program answers. `tests/usbredir_stub.py` has the shared part (`Device`) and four devices: a capture stick that only records, a camera of Motion JPEG, a keyboard whose mouse interface cannot be set up, and one that answers nothing at all.

- **The protocol** is usbredir's, from its published description (`docs/usb-redirection-protocol.md` of the spice project's usbredir). Only facts were taken from it, no code.
- **The greeting's own header is 12 bytes,** with an identifier of 32 bits. Every later one is 16 bytes, with 64 bits, once both sides announced that capability. QEMU's xHCI wants the capabilities for packet sizes, 64-bit identifiers and 32-bit bulk lengths.
- **The endpoints and interfaces are announced before the connection** (`ep_info`, `interface_info`, then `device_connect`), and again after a change of an alternate setting.
- **An interrupt IN endpoint** is started by QEMU with `start_interrupt_receiving` at the guest's first poll. The program then sends its reports unasked, as `interrupt_packet`.
- **A request may be left unanswered.** The guest's driver gives it up, and QEMU sends `cancel_data_packet` with the request's identifier. The program answers with the status "cancelled".
- **The order of the options matters:** `-device usb-redir,bus=xhci.0` fails with "Bus 'xhci.0' not found" when the controller comes after it. Plugged in by QMP's `device_add`, the device has no such trap, and the plug itself is tested.
- **A camera** (`MotionCamera`) needs little: a control and a streaming interface, one Motion JPEG format with one frame size, one isochronous setting, and an answer to the probe and the commit. Each isochronous packet carries a payload header of 2 bytes (the frame's identifier, toggled for each picture, and its end) and up to 1022 bytes of JPEG. One packet of 1024 bytes a millisecond carries 1 MB/s. Two such cameras stream at once on one `qemu-xhci`, and no packet came damaged in 40 s.
  - **A write with data** (the probe, the commit) is answered with the length the guest sent. QEMU takes that as the bytes moved.
  - **Pictures of one colour each** show at a glance whether a picture was given whole and from which camera. `plain_jpeg` writes them without an encoder: every quantization step is 1, a size of a DC difference has a code of 4 bits, a block's end one of 1 bit. A picture of 640×480 takes 9 KB. Cut short before its end marker, it is a frame that the class calls good and the decoder refuses.
- **Speeds:** low speed was used on the xHCI and on `pci-ohci`, high speed on `usb-ehci`.

## How long a control request may take

| Whose limit | What it says |
|---|---|
| USB 2.0, 9.2.6.4 | A request without data is completed within 50 ms. With data, the first packet comes within 500 ms, each next within 500 ms, the status within 50 ms after the last |
| USB 2.0, 9.2.6.5 | A class request has the same limits, unless its class says otherwise |
| USB 2.0, 9.2.6.1 | 5 s for any command at all |
| `usb_host` until 2026-12-31 | 5 s for each request, measured as 5.5 s |
| `usb_host` since 211-DRV-0008 | about 1 s for a request to a HID interface, 5 s for any other |
| `usb_host` since [000-DRV-0185](../issues-done/000-DRV-0185-a-device-silent-from-the-start.done) | also about 1 s in the first two tries at a new device on a root port and in the first of two behind a hub; 5 s in the last |

**Why it matters here.** `usb_host` waits for a control request itself and serves no other client meanwhile. A device whose mouse interface never answered took three requests of 5.5 s in a try, and the next try followed at once. Another keyboard's keys then came after 15.8 to 16.1 s each, for 100 s. With the shorter limit, and a try ended after two requests without an answer, no key took longer than 1.8 s, and the interface was given up after 39 s.

**A device silent from the start** had three tries of 5.5 s, one straight after the other: the pause between them was counted from the beginning of the scan. Another keyboard's key came after 16.8 s. With two short tries, and the pause counted from the scan's end, the slowest three keys take 5.5, 1.3 and 1.1 s.

**What stays:** the 2 s of each try at an interface, and the 5.5 s of the last try at a device. Deferring the answer to a control request, as `usb_host` does for bulk transfers on xHCI (000-DRV-0101), would free the disks and cameras from the first of them. A keyboard would still wait, because `usb_hid` waits for its own request. The second is `usb_host`'s own set-up of the device, which would have to become steps of its loop.
