# 000-DRV-0175 — `usb_host` on EHCI and OHCI: the data toggle after a bulk transfer that failed

**Type:** driver fix (USB host) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-30: the fix and its host cases made) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.1, MC-12.1

## Problem

Found on 2026-12-30 by reading, while 000-DRV-0174's question was asked of the USB drivers: what is left behind when a transfer is given up?

A bulk endpoint's packets carry DATA0 and DATA1 by turns, and each side keeps its own count. A receiver that gets the wrong one takes the packet for a repeat: it acknowledges it and drops it (USB 2.0, 8.6). So the two sides may start again from DATA0 only together. The device does so when its halt is cleared (`CLEAR_FEATURE ENDPOINT_HALT`), which `usb_host` sends after a stall.

- **EHCI** (`ehci.rs`, `reset`): the queue head went back to DATA0 after any failure: a stall, no answer in time, a packet lost three times. After the last two the device was told of nothing. Where it stood at DATA1, the next packet was dropped, IN or OUT.
- **OHCI** (`ohci.rs`, `run`): the same after a packet lost three times. After no answer in time it was right already.
- **EHCI, a stall taken for an error:** a try that is lost and repeated leaves its bit in the status. A stall that came after it was named a transaction error, and the device's halt was not cleared. The tries left (CERR) tell the two apart: an error halts the queue with none left (EHCI 1.0, table 3-16).

**What it does to the drivers above:**
- `usb_storage` checks each command's tag and the length, so it takes no wrong data. But the reset and the claim that should bring the device back meet a dropped command, and then a wait of 30 s.
- `usb_serial` on OHCI, `link`'s converter, loses up to a packet (64 bytes) of the write after the failed one.
- xHCI and DWC2 are not touched: xHCI clears both sides after every error and keeps the toggle when it stops a transfer; DWC2 keeps what the core says.

## What was done

- `ehci.rs`: `reset` takes the queue head's toggle over, and starts from DATA0 after a stall alone. A halt with tries left is a stall.
- `ohci.rs`: after a halt that is not a stall the endpoint descriptor keeps its toggle carry.

## Acceptance criteria

- [x] **Host models:** `tests/usb_ehci_host.rs`: 0 to 3 packets go through, then the device only NAKs, or a packet is lost three times; the next transfer, IN and OUT, begins with the toggle the device expects, and no packet is taken for a repeat. A stall after a lost try is named a stall. `tests/usb_ohci_host.rs`: the same after a packet lost three times. All of them fail with the drivers before the change.
- [ ] The groups with USB devices on EHCI and OHCI, on both architectures, and all host tests.

**Not shown:** a real device after such a failure. QEMU's USB packets carry no toggle, so no QEMU run can show the fault or its mend.

**Checked beside it, nothing found:** `usb_storage` when a read is held back for 36 s, past `usb_host`'s 30 s (QEMU 8.2.2, x86-64, 4 CPUs, 2026-12-30, `usb-storage` on `qemu-xhci` and on `usb-ehci`, the throttling of 000-DRV-0174's check, the drivers of `main`). The read is given up, the device reset and claimed again, and the read repeated. 88,526 reads on xHCI and 16,730 on EHCI were all right, none of another sector. Logs: `usb-late-xhci.log`, SHA-256 fc275325…; `usb-late-ehci.log`, d7ca9278….

## Related

[211-DRV-0053](211-DRV-0053-a-usb-disk-that-missed-a-transfer-comes-back.md), [213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md), [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done), [205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md).
