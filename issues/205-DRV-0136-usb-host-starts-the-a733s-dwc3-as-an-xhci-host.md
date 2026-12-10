# 205-DRV-0136 — `usb_host` starts the A733's DWC3 as an xHCI host, for Effector's cable

**Type:** driver (`usb_host`) · **Owner:** `DRV`: the code is this Claude session's, on `claude/205-DRV-0136-a733-dwc3-host`; the board run is MOB / Codex's, with 205-KRN-0343 (the maintainer's priority, 2026-12-10) · **Priority:** P0 · **Status:** open (2026-12-10) · **Blocked by:** [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) (init's grants from the tree) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-6.1, MC-12.1

## Problem

The maintainer wants the Orange Pi 4 Pro's (A733) USB working first, so that Effector's cable can debug the board ([205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)). The cable (CH340 `1a86:7523`) sits on the SoC's DWC3, an xHCI at 0x06a00000 (1 MiB) with the DWC3's globals at +0xC100. `usb_host` drives an xHCI today only as PCI gives it, with the controller already in host mode. A DWC3 must first be put in host mode and its PHY set up. KRN's request: `DRV/2026-12-10T1752Z-KRN-a733-usb-host-the-maintainers-priority.md` on `internal-dev-messages`.

## The slot contract with init (205-KRN-0343)

The first xHCI's slots, as on PCI, so the rest of `usb_host` is unchanged:
- **`SLOT_DEV0`:** the DWC3 node's register range as one MMIO capability. The xHCI's capability registers are at offset 0 and the DWC3's globals at +0xC100, inside the same range.
- **`SLOT_MEM`:** the xHCI's DMA region, as for a PCI xHCI. Below 4 GiB unless the controller reports 64-bit addressing (HCCPARAMS1.AC64).
- **No interrupt slot:** `usb_host` polls its controllers. If the board shows a need, that is a change of its own.
- **The arguments:** the node's compatible, `snps,dwc3`, and its parent's (`allwinner,sunxi-plat-dwc3`). Only with those does `usb_host` run the DWC3's host-mode start. A PCI xHCI gives no such word, and its path stays as it is.
- **Clocks, resets, PHY and power outside the range:** init's, as narrow as the firmware leaves them needing (KRN-0343 step 2). The driver writes only inside its own range.

## Plan

1. **Host mode** when the arguments name `snps,dwc3`, before `Xhci::init`. GCTL at +0xC110 gets PRTCAPDIR = host, after a core soft reset if the firmware left the core in device mode. Then the USB2 and USB3 PHY configuration words at +0xC200 and +0xC2C0, as Linux's `dwc3` core does for this IP. Each value is checked against Linux v7.0's `drivers/usb/dwc3/` and the board's own reading of what the firmware left.
2. **Then the xHCI** is driven as now. A line names what the firmware left: GCTL, GSNPSID and the PHY words, read before any write.
3. **Host tests** on a register model: host mode set before `Xhci::init`; no write without `snps,dwc3`; a core left in device mode reset first; the PCI path unchanged.
4. **The x86 path is shared:** the x86 groups with the usb suites ("x86: USB image", and the usb, ehci and ohci suites) pass before landing. The Ryzen, the DEXP and the MacBook use the same `usb_host`.

## Acceptance criteria

- [ ] Host tests as in step 3; each fails when its line of the change is undone.
- [ ] The x86 usb suites pass unchanged.
- [ ] On the Orange Pi 4 Pro (MC-12.1): the DWC3 in host mode, its ports listed, and the CH340 enumerated. Then Effector's cable answers `hello` through it.

## Related

- [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md): init's side.
- [100004-DRV-0067](100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md): the earlier boards' platform EHCI and OHCI in `usb_host`.
