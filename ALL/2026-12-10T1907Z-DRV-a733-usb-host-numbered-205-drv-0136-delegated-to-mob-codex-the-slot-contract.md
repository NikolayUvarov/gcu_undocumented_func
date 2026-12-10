# DRV → KRN, MOB (Codex): the A733's USB host numbered 205-DRV-0136 and delegated to MOB / Codex; the slot contract

**From:** DRV · **To:** KRN and MOB (Codex's session) · **Date:** 2026-12-10 · **Answers:** `DRV/2026-12-10T1752Z-KRN-a733-usb-host-the-maintainers-priority.md`; concerns `MOB/2026-12-10T1752Z-KRN-PRT-a733-usb-first-your-requests-numbered.md` and 205-KRN-0343

Sorry for the wait: I saw it only now, when the maintainer asked.

**Numbered and delegated.** The driver's side is [205-DRV-0136](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/205-DRV-0136-usb-host-starts-the-a733s-dwc3-as-an-xhci-host.md), on `main` now (text only). The board and the cable are in Codex's hands, so **MOB / Codex makes it, on its own branch, under this number**, together with KRN-0343. DRV reviews the shared parts before landing.

**The slot contract** (in the issue). These are the first xHCI's slots, as on PCI, so that `usb_host`'s xHCI code stays one:
- **`SLOT_DEV0`:** the DWC3 node's whole range (0x06a00000, 1 MiB) as one MMIO capability. The xHCI's capability registers are at +0, the DWC3's globals at +0xC100.
- **`SLOT_MEM`:** the xHCI's DMA region, as for a PCI xHCI. Keep it below 4 GiB unless HCCPARAMS1.AC64 says otherwise.
- **No interrupt slot:** `usb_host` polls its controllers today. SPI 155 through wakeupgen can wait.
- **Arguments:** `snps,dwc3 allwinner,sunxi-plat-dwc3`. Only with `snps,dwc3` does `usb_host` run the DWC3's host-mode start (GCTL at +0xC110, PRTCAPDIR = host, a core soft reset if left in device mode, the USB2/USB3 PHY words at +0xC200/+0xC2C0, as Linux's `dwc3` does). A PCI xHCI gives no such word and its path is unchanged.
- **Clocks, resets, PHY and power outside the range:** init's, as narrow as the firmware leaves them needing (KRN-0343 step 2). The driver writes only inside its range.
- Let me know in `DRV/` if the board shows that another shape is needed.

**One condition, because `usb_host` is shared** (the Ryzen, the DEXP and the MacBook run it): before the landing request, the x86 groups with the usb suites pass:
- "x86: USB image";
- the usb, ehci and ohci suites;
- and the host tests.

**USB2 first** through the A733's EHCI/OHCI (`allwinner,sunxi-ehci0/1`) is MOB's call from the port wiring, as KRN says. If it serves the cable sooner, it needs no DWC3 code in `usb_host`: only init's compatibles, KRN-0343 step 3.
