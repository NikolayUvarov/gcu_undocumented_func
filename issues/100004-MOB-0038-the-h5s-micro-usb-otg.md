# 100004-MOB-0038 — The H5's micro-USB OTG: what is reachable, host or gadget, and the plan

**Type:** plan (a board's port), driver later · **Owner:** `MOB` · **Priority:** P3 · **Status:** open (2026-12-13: what is reachable read from the tree and the board's log; the plan below) · **Blocked by:** how the board is powered on the bench (the maintainer's answer); a MUSB driver for the gadget side (not made) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-2.3, MC-12.1, MC-12.3

## Problem

The Orange Pi Zero Plus 2's micro-USB socket is the H5's USB0, an OTG port. Nothing in MIND Core says what it can do there. The phone (100000) has the same kind of port, so the answer is wanted before it.

## What the board has (sources)

- **The controllers behind the socket** (Linux v6.12's `sun50i-h5-orangepi-zero-plus2.dtb`, `tests/data/fdt/orangepi-zero-plus2-h5.dtb`):
  - `usb@1c19000`, `allwinner,sun8i-h3-musb`, the Mentor MUSB OTG controller, `dr_mode = "peripheral"`, `okay`;
  - `phy@1c19400`, `allwinner,sun8i-h3-usb-phy`, with `pmu0` at 0x01C1A800: the PHY of USB0 and of the three host ports;
  - `usb@1c1a000` and `usb@1c1a400`, HCI0's EHCI and OHCI, the host controllers USB0 can be routed to. The PHY's `PHY_OTGCTL` (+0x20 of the PHY's range, bit 0 in Linux's `phy-sun4i-usb.c`) routes USB0 to the MUSB (1) or to HCI0 (0).
  - No VBUS regulator, no ID or VBUS-detect GPIO in the tree: the socket is the board's 5 V input, and the board cannot power a device on it.
- **What MIND Core does with it today** (release 202612130843, exact `main` 7ffb81e37, on the H5, 2026-12-13):
  - U-Boot left HCI0 running; the kernel halts its EHCI and puts its OHCI in reset (`THE FIRMWARE LEFT THE EHCI AT 0x1c1a000 RUNNING: HALTED`, 100004-KRN-0307);
  - `usb_host` drives HCI0 as `EHCI 0` with its companion `OHCI 0`, one port, `PORTSC 00001000` (nothing attached), the same as HCI2 and HCI3 (100004-MOB-0019);
  - nothing drives the MUSB.

## What is reachable

1. **Host mode, through HCI0:** already driven. U-Boot's `usb start` routed USB0 to HCI0, and `usb_host` serves it. A device on the socket needs 5 V the board does not give: an OTG cable with a powered hub, and the board itself powered through the header's 5 V pins (2 and 4), not through this socket. Not tried.
2. **Gadget mode, through the MUSB:** what the tree asks for (`dr_mode = "peripheral"`). The board becomes a USB device of the host that powers it: with a data cable from a PC, MIND Core could offer the link (CDC-ACM, as `usb_serial` is the host side of today) or a log over USB, as 100005-MOB-0031 does for the POCO C40. It needs a MUSB peripheral driver (none in MIND Core), the PHY routed to the MUSB, and the MUSB's page and clock from `init` (KRN). Not made.

## Plan

1. **Ask how the H5 is powered on the bench:** a charger or a PC's port on the micro-USB, or the header. With a PC's port, gadget mode can be tested with no new cable; with a charger, neither mode is tested without a change on the bench.
2. **Gadget first** (the tree's mode, and the useful one for a board without Ethernet): a `musb` driver of the device side, endpoint 0 and two bulk endpoints, CDC-ACM, in a new directory (MOB's), host-tested against a model; `init`'s grant of the MUSB's page and the PHY's route bit asked of `KRN` with exact registers when the driver is ready.
3. **Host mode** only with a powered OTG hub and header power, if a need comes; it needs no new code.

## Acceptance criteria

- [x] What is reachable, from the tree and the board's log, written down (above).
- [ ] The bench's power known (the maintainer's answer), and the plan's next step chosen by it.
- [ ] Gadget mode: the PC sees the board as a USB device (its descriptors read on the PC), on the H5, with the build named (MC-12.1). Not claimed until seen.

## Related

- [100004-MOB-0019](100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md), [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done): the host ports.
- 100004-MOB-0033: the Zero 3's USB-C OTG, the same question on the H616.
- 100005-MOB-0031: a log over USB on the POCO C40.
