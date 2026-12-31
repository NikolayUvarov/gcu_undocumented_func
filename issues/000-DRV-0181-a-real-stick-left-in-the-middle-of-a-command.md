# 000-DRV-0181 — a real stick left in the middle of a command is found again by the next driver

**Type:** driver, defect · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.4, MC-6.6, MC-12.1

The part of [000-DRV-0180](../issues-done/000-DRV-0180-a-stick-left-in-the-middle-of-a-command.done) that QEMU's device could not show.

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

Three things were wrong:

1. **Half of the reset recovery.** Bulk-Only Transport 1.0, 5.3.4, asks for three requests: the class's reset, then CLEAR_FEATURE(ENDPOINT_HALT) of the bulk IN and of the bulk OUT endpoint. The last two also start the device's data toggles again (USB 2.0, 9.4.5), so the controller's have to start again with them. On EHCI they do since 000-DRV-0175. On xHCI, OHCI and DWC2 a client's request changed the device's side alone.
2. **The recovery came too late.** It waited for the first command to fail, and one that is never answered takes `usb_host`'s 30 s. `init` sets a restarted disk driver's windows again within about 10 s a partition, so even a recovery that worked would have come after `init` had given up.
3. **The class's reset does not end the old command on this stick.** With the first two mended (release 202612310158) the stick came back after five kills of six under load. After the third it sent a packet of the old command's data 13 ms after the reset, where the 13 bytes of a command's status were expected, and then answered nothing for 30 s, a second reset in full included:

```
192.360 usb_storage: [USB] STORAGE: FFFF:5678 WAS HELD BY A DRIVER THAT ENDED: RESET BEFORE ITS FIRST COMMAND
192.373 usb_host: [USB] SLOT 1 ENDPOINT 82: COMPLETION 3; THE ENDPOINT IS RESET
222.373 usb_storage: [USB] STORAGE: FFFF:5678 HAS NO MEDIUM OR IS NOT READY; THE NEXT DEVICE
```

Linux's `usb-storage` does not rely on the class's reset either: after an error it resets the port, and only if that fails sends the class's reset ("USB Storage: port reset on transport error", Matthew Dharm, 2005).

## What was done

- **[`usb.wit`](../idl/usb.wit) 1.8:**
  - the description that `claim` gives says, in a byte after the rest, that the interface's last owner ended while it held it. It is said once. A release says nothing of the kind, and neither does a device newly plugged in;
  - **`reset`** sets a claimed interface's device up anew, as if it had been unplugged and plugged in. It is refused while another client holds an interface of the device.
- **`usb_host`:**
  - `reset` takes the device off its root or hub port, and the next scan resets the port and sets the device up again, on all four controllers. An EHCI root port is now reset at every further try, still enabled or not, as xHCI's is since 000-DRV-0079;
  - a client's CLEAR_FEATURE(ENDPOINT_HALT) starts the controller's data toggle of that endpoint again, halted or not: on xHCI by Stop Endpoint and one Configure Endpoint that drops the endpoint and adds it as it was (xHCI 4.6.6; Linux's `xhci_endpoint_reset` does the same), or by Reset Endpoint if it is halted; on OHCI in the endpoint descriptor; on DWC2 in the channel's record. An endpoint that is polled or streams keeps its own, since transfers are queued on it.
- **`usb_storage`:**
  - a device whose last owner ended holding it has its port reset before anything is asked of it: `[USB] STORAGE: FFFF:5678 WAS HELD BY A DRIVER THAT ENDED: ITS PORT IS RESET BEFORE ANYTHING IS ASKED OF IT`. Where `usb_host` refuses, the class's reset in full comes before the first command;
  - while it runs, a device that misses a transfer gets the class's reset in full, as before the reset alone. One still silent after it has its port reset, and the next request finds it.

- **Found by a review of the branch, 2026-12-31, and put right before landing:**
  - **Behind a hub the reset could lose the stick.** A hub's port had one try at its device, and one status the hub did not give ended the search. One failure after the reset, and the disk was gone until it was plugged in again. Now a hub's port has two tries, and a hub that does not answer is asked again, three times in a row at most, on all four controllers.
  - **EHCI:** an endpoint whose reports are read can no longer be kept polled as a bulk stream as well, or used for a single transfer. Together they left 64 descriptors to nobody. No client of ours does it.
  - **EHCI:** a missed complete-split of an IN is an error and no stall, although it halts the endpoint with tries left (EHCI 1.0, table 4-13, as Linux's `ehci-q.c` cites it).
  - **EHCI:** the mark of a lost packet stays on one packet when that packet itself has an error.
  - **DWC2:** a Bluetooth controller's events wait for a late client, as on the other three (700-DRV-0178).
  - The tests are in the host models of EHCI and DWC2, and all but the packet's mark have one. They fail with the driver as it was.

## Acceptance criteria

- [x] **Host tests:** OHCI and DWC2 in their models: after an odd number of packets each way, both endpoints cleared without a stall, the next command reaches the device and its answer the host; EHCI, OHCI and DWC2: a device set up anew is reset once on its port, its handles ended, a neighbour behind the same hub not touched (`tests/usb_ehci_host.rs`, `tests/usb_ohci_host.rs`, `tests/usb_dwc2_host.rs`). The claim's byte, said once; the three requests and their order (`tests/usb_storage_host.rs`). xHCI has no model: it is shown in QEMU and on the MacBook.
- [ ] **QEMU, x86 and aarch64:** the USB image's suite and the groups that use `usb_host`.
- [x] **A real stick:** on the MacBook Pro, `usb_storage` killed at least twice while files are written. Each time the disk comes back with its three windows and without a restart of the machine, and the files written after it read back as written. Bench release 202612310219, 2026-12-31: ten kills in five runs, the stick back within 0.25 s, its three windows set again 2.0 s after the kill, every write tried again went through within 4.7 s, and none of the 30 files read back had a wrong byte. The logs' SHA-256 begin 9893be60, a73b9807, 8e284735, f4b145fd and d2b30ea6. The table with the two ways that failed is in [hwdocs](../hwdocs/usb-stick-ffff-5678.md).

## Related

[000-DRV-0180](../issues-done/000-DRV-0180-a-stick-left-in-the-middle-of-a-command.done), 000-DRV-0175 (the toggles on EHCI and OHCI), [211-DRV-0053](211-DRV-0053-a-usb-disk-that-missed-a-transfer-comes-back.md).
