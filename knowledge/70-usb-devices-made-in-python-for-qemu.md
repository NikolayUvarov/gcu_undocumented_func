# USB devices made in Python for QEMU, and how long a request may take

Learned in 205-DRV-0170 and [211-DRV-0008](../issues/211-DRV-0008-usb-mouse-on-real-hardware.md), 2026-12-30 and 2026-12-31. Everything measured here was measured on LEG9 with QEMU 8.2.2, x86_64 under TCG, 4 CPUs (MC-12.1). It says nothing of a real device.

## A device of our own behind `usb-redir`

QEMU's devices never fail their setup, never stall a class request and never fall silent. A device that does is written as a small program: QEMU's `usb-redir` passes every request of the guest to a socket, and the program answers. `tests/usbredir_stub.py` has the shared part (`Device`) and two devices: a capture stick that only records, and a keyboard whose mouse interface cannot be set up.

- **The protocol** is usbredir's, from its published description (`docs/usb-redirection-protocol.md` of the spice project's usbredir). Only facts were taken from it, no code.
- **The greeting's own header is 12 bytes,** with an identifier of 32 bits. Every later one is 16 bytes, with 64 bits, once both sides announced that capability. QEMU's xHCI wants the capabilities for packet sizes, 64-bit identifiers and 32-bit bulk lengths.
- **The endpoints and interfaces are announced before the connection** (`ep_info`, `interface_info`, then `device_connect`), and again after a change of an alternate setting.
- **An interrupt IN endpoint** is started by QEMU with `start_interrupt_receiving` at the guest's first poll. The program then sends its reports unasked, as `interrupt_packet`.
- **A request may be left unanswered.** The guest's driver gives it up, and QEMU sends `cancel_data_packet` with the request's identifier. The program answers with the status "cancelled".
- **The order of the options matters:** `-device usb-redir,bus=xhci.0` fails with "Bus 'xhci.0' not found" when the controller comes after it. Plugged in by QMP's `device_add`, the device has no such trap, and the plug itself is tested.
- **Speeds:** low speed was used on the xHCI and on `pci-ohci`, high speed on `usb-ehci`.

## How long a control request may take

| Whose limit | What it says |
|---|---|
| USB 2.0, 9.2.6.4 | A request without data is completed within 50 ms. With data, the first packet comes within 500 ms, each next within 500 ms, the status within 50 ms after the last |
| USB 2.0, 9.2.6.5 | A class request has the same limits, unless its class says otherwise |
| USB 2.0, 9.2.6.1 | 5 s for any command at all |
| `usb_host` until 2026-12-31 | 5 s for each request, measured as 5.5 s |
| `usb_host` since 211-DRV-0008 | about 1 s for a request to a HID interface, 5 s for any other |

**Why it matters here.** `usb_host` waits for a control request itself and serves no other client meanwhile. A device whose mouse interface never answered took three requests of 5.5 s in a try, and the next try followed at once. Another keyboard's keys then came after 15.8 to 16.1 s each, for 100 s. With the shorter limit, and a try ended after two requests without an answer, no key took longer than 1.8 s, and the interface was given up after 39 s.

**What stays:** the 2 s of each try. Deferring the answer to a control request, as `usb_host` does for bulk transfers on xHCI (000-DRV-0101), would remove them.
