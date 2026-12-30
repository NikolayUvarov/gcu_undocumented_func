# 000-DRV-0177 — `usb_host` on EHCI, OHCI and DWC2: a polled endpoint that failed is polled again for its next owner

**Type:** driver fix (USB host) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-30: the fix and its host cases made) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-6.1, MC-12.1

## Problem

Found on 2026-12-30 by reading, next to [000-DRV-0175](000-DRV-0175-the-data-toggle-after-a-failed-bulk-transfer.md).

`usb_host` polls some of a device's IN endpoints itself and keeps what arrives for the interface's owner: a keyboard's keys, a serial converter's bytes. The endpoint stops when a packet is lost three times or the device stalls it. Its owner is told, and is to give the interface back and claim it again.

- On xHCI the endpoint is polled again from that claim on ([213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md)).
- On EHCI, OHCI and DWC2 it stayed stopped. Every later owner got the same error, until the device was unplugged or the machine restarted.

So one burst of noise on the bus could end a keyboard or the `link` cable's converter for good on the boards with these controllers: the Allwinner ones (H5, H616, A733: EHCI and OHCI) and those with DWC2.

**`usb_hid` did not give the interface back** when its keyboard or pointer failed that way: it took the device for gone and only forgot it. `usb_host` still held the interface as claimed, so nobody could claim it again, on xHCI too. `usb_serial` gives it back.

**A hub on xHCI** went deaf the same way. `usb_host` polls the hub's own endpoint for its ports' changes, and no claim ever revives that one: every plug and unplug behind the hub went unnoticed until the hub was plugged in again. On the other three controllers the hub's ports are asked one by one from then on.

**On xHCI, beside it:** after a stall the endpoint was polled before the device was told to end its halt. A poll that came first met the halt again and stopped the endpoint for the new owner too.

## What was done

- `ehci.rs`, `ohci.rs`, `dwc2.rs`: `Bus::revive`. An endpoint that failed gets its transfers anew. After a lost packet its data toggle is kept, since the device was told of nothing. After a stall the device's halt is cleared first (`CLEAR_FEATURE ENDPOINT_HALT`) and both sides start from DATA0.
- `main.rs`: a claim revives the interface's polled endpoints on all four controllers. On xHCI the device's halt is cleared before the endpoint is polled.
- `main.rs`, a hub on xHCI: when its endpoint fails, it is polled again at the next scan, and every port is asked once for what was missed.
- `usb_hid`: gives the interface back when its endpoint fails, and claims it again 500 ms later. After more than three failures in a row soon after a setup it waits 5 s, so that a broken device does not fill the log.
- A test build of `usb_host`, `lose-a-poll`, takes each new polled endpoint for failed after its fourth report, once. The new QEMU suite `usbpolls`, in the gate's "services, storage, audio" group, uses it.
- The log: `POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION n (…), n TIMES SO FAR`. It and the failure's own line are written for the first three times and then at 4, 8, 16 and on, as on xHCI.

## Acceptance criteria

- [x] **Host models** (`tests/usb_ehci_host.rs`, `usb_ohci_host.rs`, `usb_dwc2_host.rs`, `a_polled_endpoint_that_failed_is_polled_again_for_its_next_owner`): the endpoint fails after a packet lost three times, with the device at DATA0 and at DATA1, and after a stall. After the claim the next reports arrive, each once and in order. Repeated failures leave no transfer behind.
- [x] **The cases see the faults:** with `revive` doing nothing all three fail. With the toggle always started again EHCI and OHCI fail (DWC2 keeps it in its pipe). With the device's halt left all three fail. With OHCI's old transfers not freed OHCI fails.
- [x] **In QEMU** (`usbpolls`, 8.2.2, x86-64, 4 CPUs, 2026-12-30): a keyboard on xHCI, EHCI and OHCI in turn types two keys, its endpoint is taken for failed, and two more keys arrive without a replug, each once. With the old `usb_hid` the suite fails on xHCI: the two later keys never come. Then a hub on xHCI, whose own endpoint fails the same way, tells of a keyboard plugged in and out four times; without its revival the suite fails, an unplug unseen. Run on an image of `000-LNK-0069`'s branch with this branch's `usb_host` and `usb_hid`.
- [ ] The groups with USB devices on xHCI, EHCI and OHCI, on both architectures, and all host tests.

**Not shown:**
- a failure of this kind on a real controller of any of the four. In QEMU the endpoint is only taken for failed: the controller itself has not halted it;
- the xHCI order after a stall, which has no host model: by reading and by the build only.

**Left as it is:** `bt_hci` stops for good when its controller's endpoint fails (`THE CONTROLLER IS GONE: STOPPED`). Its radio has to be brought up again from the start: 700-BLT-0018, on this branch's next.

## Related

[000-DRV-0175](000-DRV-0175-the-data-toggle-after-a-failed-bulk-transfer.md), [213-DRV-0131](213-DRV-0131-a-failed-polled-endpoint-is-polled-again-for-its-next-owner.md), [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done), [205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md).
