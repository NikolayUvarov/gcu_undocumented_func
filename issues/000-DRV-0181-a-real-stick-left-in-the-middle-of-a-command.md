# 000-DRV-0181 — a real stick left in the middle of a command is found again by the next driver

**Type:** driver, defect · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.4, MC-6.6, MC-12.1

The part of [000-DRV-0180](000-DRV-0180-a-stick-left-in-the-middle-of-a-command.md) that QEMU's device could not show.

## Problem

000-DRV-0180 made `usb_storage` reset a device that does not answer its first command: a Bulk-Only Mass Storage Reset, then the command again. In QEMU every kill in the middle of a command is recovered from. On the MacBook Pro it was not (2026-12-31, bench release 202612310009, which holds that change; the boot stick `FFFF:5678` on the xHCI controller, bulk IN endpoint 82h). While a program wrote files to the stick, `kill` ended `usb_storage`:

```
2781.034 init: [INIT] usb_storage PID=8 KILLED
2801.035 init: [INIT] usb_storage: PARTITION 3 IS NOT THE STORE'S IT WAS: NO WINDOW FOR THE BLOCK STORE
2811.035 init: [INIT] usb_storage: PARTITION 1 IS NOT THE ONE VFS_SERVER HAD: WINDOW 2 NOT SET AGAIN
2841.556 usb_storage: [USB] STORAGE: FFFF:5678 HAS NO MEDIUM OR IS NOT READY; THE NEXT DEVICE
2843.475 usb_storage: [USB] NO MASS STORAGE DEVICE
```

A second kill ended the same way after 60 s: two commands of 30 s each without an answer. **The machine had lost the disk it runs from until it was restarted.**

Two things were wrong:

1. **Half of the reset recovery.** Bulk-Only Transport 1.0, 5.3.4, asks for three requests: the class's reset, then CLEAR_FEATURE(ENDPOINT_HALT) of the bulk IN and of the bulk OUT endpoint. The last two also start the device's data toggles again (USB 2.0, 9.4.5), so the controller's have to start again with them. On EHCI they do since 000-DRV-0175. On xHCI, OHCI and DWC2 a client's request changed the device's side alone.
2. **The recovery came too late.** It waited for the first command to fail, and one that is never answered takes `usb_host`'s 30 s. `init` sets a restarted disk driver's windows again within about 10 s a partition, so even a recovery that worked would have come after `init` had given up.

## What was done

- **[`usb.wit`](../idl/usb.wit) 1.8:** the description that `claim` gives says, in a byte after the rest, that the interface's last owner ended while it held it. It is said once. A release says nothing of the kind, and neither does a device newly plugged in.
- **`usb_host`:** a client's CLEAR_FEATURE(ENDPOINT_HALT) starts the controller's data toggle of that endpoint again, halted or not:
  - on xHCI by Stop Endpoint and one Configure Endpoint that drops the endpoint and adds it as it was (xHCI 4.6.6; Linux's `xhci_endpoint_reset` does the same), or by Reset Endpoint if it is halted;
  - on OHCI in the endpoint descriptor, on DWC2 in the channel's record;
  - an endpoint that is polled or streams keeps its own, since transfers are queued on it.
- **`usb_storage`:** sends the three requests before its first command to a device whose last owner ended holding it, and says so: `[USB] STORAGE: FFFF:5678 WAS HELD BY A DRIVER THAT ENDED: RESET BEFORE ITS FIRST COMMAND`. The same three take the place of the reset alone where a device does not answer.

## Acceptance criteria

- [x] **Host tests:** OHCI and DWC2 in their models: after an odd number of packets each way, both endpoints cleared without a stall, the next command reaches the device and its answer the host (`tests/usb_ohci_host.rs`, `tests/usb_dwc2_host.rs`); the claim's byte, said once; the three requests and their order (`tests/usb_storage_host.rs`).
- [ ] **QEMU, x86 and aarch64:** the USB image's suite and the groups that use `usb_host`.
- [ ] **A real stick:** on the MacBook Pro, `usb_storage` killed at least twice while files are written. Each time the disk comes back with its three windows and without a restart of the machine, and the files written after it read back as written.

## Related

[000-DRV-0180](000-DRV-0180-a-stick-left-in-the-middle-of-a-command.md), 000-DRV-0175 (the toggles on EHCI and OHCI), [211-DRV-0053](211-DRV-0053-a-usb-disk-that-missed-a-transfer-comes-back.md).
