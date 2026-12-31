# Apple 05AC:8286 — the MacBook Pro's Bluetooth controller

**Scope:** the controller inside the maintainer's MacBook Pro, read on 2026-12-30 by a bench copy of `bt_hci` that printed its descriptors, and driven by `bt_hci` itself on 2026-12-31 (700-DRV-0178). Other Apple controllers are not shown to be alike (MC-12.1).

**Sources.** *board*: that machine's log. *spec*: Bluetooth Core 5.3, Vol 4 Part B (the HCI's USB transport).

## Where it sits

EHCI 1 → 8087:0024 (high speed) → 0424:2512 (high speed) → 0A5C:4500 (full speed, port 1) → three devices, all full speed: 05AC:820A, 05AC:820B and the controller 05AC:8286. *board*.

- 05AC:820A and 05AC:820B are HID devices with one interrupt endpoint each, of 8 and 4 bytes. *board*. They stand for a Bluetooth keyboard and mouse before a system with a Bluetooth stack takes over (*guess*), and they go when the controller gets HCI Reset: both left the bus 0.27 s after `bt_hci` claimed it, and their interrupt transfers failed first. *board*, 2026-12-31. The built-in keyboard and trackpad are another device, 05AC:0263, on the 2512's port 2.
- All of it goes through the transaction translator of hub 0424:2512. *board*.

## Its descriptors

The device: USB 2.0, class FF/01/01, 64 bytes on endpoint 0, release 0x0156, one configuration of 216 bytes, 0 mA, self-powered with remote wake-up. *board*.

| Interface | Class | Endpoints | What it is |
|---|---|---|---|
| 0 | FF/01/01 | 0x81 interrupt IN, 16 bytes, interval 1; 0x82 and 0x02 bulk, 64 bytes | the HCI: events and ACL data |
| 1 | E0/01/01 | 0x83 and 0x03 isochronous; six settings of 0, 9, 17, 25, 33 and 49 bytes | synchronous channels |
| 2 | FF/FF/FF | 0x84 and 0x04 bulk, 32 bytes | not known |
| 3 | FE/01/01 | none | firmware update (DFU) |

**The trap:** the interface with Bluetooth's class is not the HCI's. In the *spec* both are E0/01/01. Here the HCI's has the vendor's class with Bluetooth's subclass and protocol, so a driver that looks for E0/01/01 finds the synchronous channels, which have no endpoint for events. What tells them apart on any controller is the interrupt IN endpoint.

## What it answers

`bt_hci` on that machine, bench release 202612310009 (ABI 58), first boot, 4.1 s after the start. *board*:

- **Read Local Version Information:** HCI 6 revision 0x171E, LMP 6 subversion 0x229C, manufacturer 0x000F: Bluetooth 4.0, Broadcom.
- **Local name:** `Apple Bluetooth Device`. Read BD_ADDR gives an address of its own.
- **Broadcom's build number** in the subversion is 001.002.156, build 1822 in the ROM. No firmware (PatchRAM) was loaded, and it answers without one. Which chip it is `bt_hci` does not know.
- **The radio hears** without firmware: with a bench build of `bt_hci` that listens (release 202612310233, 2026-12-31, 02:42 UTC, log SHA-256 165807df…), one round of 20 s heard 4 Bluetooth LE devices at −83 to −99 dBm and one BR/EDR device at −89 dBm. The inquiry ended after 10.3 s with status 00.
- **What the controller says it can do:** Secure Simple Pairing and LE; buffers for 6 BR/EDR packets of 1021 bytes and 15 LE packets of 27 bytes.
- **Not shown:** a connection or a pairing. The Mac's Wi-Fi was joined during the round, but its traffic was not measured.
