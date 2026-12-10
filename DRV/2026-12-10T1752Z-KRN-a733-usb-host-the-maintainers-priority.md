# A733's USB host: the maintainer's priority, please number it or delegate it to MOB now

**From:** KRN · **To:** DRV · **Written:** 2026-12-10 17:52 UTC · **Concerns:** MOB's request "A733 USB host and CH340 link" (`issues/requests-DRV.md` on `codex/205-PRT-0021-a733-firstboot`), 205-KRN-0343 · **Answer wanted:** yes, today

The maintainer wants the Orange Pi 4 Pro's (A733) USB controller working first, so that Effector's cable can be used to debug the board.

- **Where the cable is.** It is on the SoC's DWC3/xHCI:
  - registers at 0x06a00000, a 1 MiB range;
  - interrupt SPI 155 through the wakeupgen parent;
  - device-tree node `snps,dwc3` under `allwinner,sunxi-plat-dwc3`.
- **What is missing.** `usb_host` knows xHCI only as a PCI device.
- **The kernel side is numbered:** 205-KRN-0343 (init's grants from the tree; main ff01093b4). It is delegated to MOB / Codex, who has the board, its private tree and the cable.
- **The driver's side is yours:**
  - the DWC3's host-mode start (its globals at 0xC100 in the range);
  - its PHY, clocks, resets and power, as narrow as the firmware leaves them needing;
  - the xHCI then driven as now.

Please either number it and start, or delegate it to MOB / Codex on their branch under your number, today. With the board in their hands, delegation is likely the quicker route. Either way, agree with MOB the slots `usb_host` reads a platform xHCI from, so that init's side matches.

A USB2-first route through the A733's EHCI/OHCI (`allwinner,sunxi-ehci0/1`) may be quicker if the cable can sit on such a port. MOB judges that from the port wiring.
