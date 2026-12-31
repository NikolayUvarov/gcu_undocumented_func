# 100001-DRV-0184 — A cellular modem's command interface, for one client and nothing more

**Type:** driver (`usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: `usb_host`'s side is written and tested on the models; the client and its grant are left) · **Blocked by:** for the first exchange with a modem: the service `modem` (MOB) and its grant in `init` (KRN) · **Main task:** [100001](100001-telephony-sms-and-calls-through-the-modem.md) · **Roadmap:** H / 100001 · **Constitution:** MC-2.3, MC-3.3, MC-12.1

MOB's request of 2026-12-29 (`requests-DRV.md`, "EC25 command interface on H5").

## Problem

The Quectel EC25 on the H5's expansion board has five functions behind one USB device ([hwdocs/quectel-ec25.md](../hwdocs/quectel-ec25.md)). By the vendor's numbering its commands go to interface 2. Interfaces 1 and 3 have the same class triple, FF/00/00, and 0 and 4 have FF/FF/FF. `usb_host` opened no pipes for any of them, and its rule for USB-serial converters does not fit: such a client may send vendor requests to the device as a whole.

## Plan

1. **A right of its own,** `mind::usb::BADGE_MODEM` (`usb.wit` 1.9, the wire unchanged). It claims one interface by vendor, product and interface number, with the vendor's class and exactly one bulk endpoint each way. The endpoints come from the descriptor. Any other layout is refused.
2. **No other reach.** The client's `control` goes to that interface and its endpoints, not to the device. The other functions are nobody's and get no pipes.
3. **Receiving without waiting:** `bulk-stream` with `isochronous` (1.6, on EHCI 1.7) keeps the bulk IN endpoint polled, and the client asks for what came. A client that uses `bulk` is held until an answer comes, 5 s on EHCI and 30 s on xHCI.
4. **A modem unplugged** ends the client's handle, as any device does (`not-found`).
5. **The client** is the service `modem` of 100001, MOB's, and KRN's grant of the badged client goes to it alone, only where the owner has named the device. The first check on the H5 is one bounded `AT` exchange. No registration, identity, message or call.

## Acceptance criteria

- [x] On the host, with the layout the H5 showed: interface 2 is claimed by the modem's badge and by no other, the other four by none; only its two endpoints get pipes; nothing is sent to the modem beyond its enumeration (`tests/usb_ehci_host.rs`).
- [x] Another number, class triple or product, and a layout without exactly one bulk endpoint each way, are refused.
- [x] The suites `usb`, `keys` and the USB image on both architectures: the devices served before are served as before (2026-12-31, LEG9, on 4499d440b1; `keys` on x86-64 alone, as the gate runs it).
- [ ] On the H5: one `AT` answered with `OK`, through the badged client (MOB).

## What changed for the others

Which interfaces get pipes is now asked in one place, `mind::usb::served`: every interface some class driver may claim. Before, each of the four controllers had a list of classes and of exceptions. For the devices served until now the answer is the same.

## Related

[100004-DRV-0161](../issues-done/100004-DRV-0161-h5-quectel-usb.done), [100001](100001-telephony-sms-and-calls-through-the-modem.md), [205-DRV-0169](../issues-done/205-DRV-0169-a-bulk-camera-kept-polled-on-ehci.done).
