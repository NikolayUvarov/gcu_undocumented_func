# 700-DRV-0178 — `usb_host` gives `bt_hci` the MacBook's Bluetooth controller

**Type:** driver fix (USB host) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: written, host cases pass; the run on the MacBook is next) · **Blocked by:** — · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-3.3, MC-12.1

## Problem

On the maintainer's MacBook Pro `bt_hci` ended with `[BT] 05AC:8286: NO EVENT ENDPOINT`, at every start. Two faults, both in how `usb_host` serves the controller:

1. **The wrong interface.** `is_bluetooth` took an interface by its class alone, E0/01/01. Apple's controller gives that class only to the interface of the synchronous channels, whose endpoints are isochronous. Its HCI interface has the vendor's class, FF/01/01. The descriptors are in [hwdocs/apple-05ac-8286-bluetooth.md](../hwdocs/apple-05ac-8286-bluetooth.md).
2. **No pipes on EHCI.** The controller is a full-speed device behind hubs on EHCI. EHCI made pipes only for the classes served by the other drivers, so neither a Bluetooth controller nor a USB-serial converter could have worked there, whatever their interface. Nor did it poll a bulk IN endpoint, which `usb.wit` 1.3 gives a converter. On xHCI and OHCI both work.

A standard controller also has a second E0/01/01 interface, the synchronous channels'. It was offered to `bt_hci` as well, and got it only if the HCI's was taken already.

## What was done

- `libmind/src/usb.rs`, `is_bluetooth`: subclass 1 and protocol 1, class 0xE0 or, for Apple's vendor ID, 0xFF, and an interrupt IN endpoint, where the HCI's events come. So the synchronous channels' interface no longer counts, and `bt_hci`'s reach is narrower than before on every other controller.
- `usb_host/src/ehci.rs`: pipes for a Bluetooth controller's and a converter's endpoints. A line for each interface of a device, as OHCI writes.
- `usb_host/src/main.rs`: on EHCI `reports` takes a full-speed bulk IN endpoint.
- EHCI and OHCI lose no report of a bulk endpoint or of a Bluetooth controller to a client that comes late. A full queue leaves the packets in the controller's descriptors, and the device waits. An HCI event spans several packets, so one lost packet spoils the event.
- `idl/usb.wit` says which interface is claimed; the wire is unchanged.

## Acceptance criteria

- [x] **Host model** (`tests/usb_ehci_host.rs`, `the_macbooks_bluetooth_controller_is_served_through_the_translator`): a device with this controller's own descriptors behind a hub. The HCI interface alone is offered to `bt_hci`; more event packets than the queue holds arrive whole and in order from a client that comes late; ACL data go both ways. The case fails without Apple's class and without the lossless flag.
- [x] **On the MacBook Pro**, with `bt_hci`: the HCI interface is claimed, and HCI Reset, Read Local Version Information and Read BD_ADDR are answered. Evidence for that machine only (MC-12.1). Bench release 202612310009, 2026-12-31, 00:50 UTC:
  ```
  4.091 bt_hci: [BT] CONTROLLER 05AC:8286, INTERFACE 0, EVENTS ON 81
  4.132 bt_hci: [BT] VERSION: HCI 6 REVISION 171E, LMP 6 SUBVERSION 229C, MANUFACTURER 000F (CORE 4.0, BROADCOM)
  4.197 bt_hci: [BT] LOCAL NAME "Apple Bluetooth Device"
  ```
- [ ] QEMU's groups with USB devices on xHCI, EHCI and OHCI, on both architectures, and all host tests.

**Not shown:** a USB-serial converter behind EHCI on a real machine. The code path is the same as the controller's.

## Related

[700-DRV-0043](700-DRV-0043-usb-host-hands-out-bluetooth-controllers.md), [800-DRV-0034](800-DRV-0034-usb-host-serves-serial-converters.md), [700-BLT-0018](700-BLT-0018-bluetooth-starts-over-after-its-controllers-endpoint-failed.md), [205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md).
