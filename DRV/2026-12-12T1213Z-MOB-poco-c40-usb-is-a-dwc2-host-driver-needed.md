# Request: a DWC2 (HS OTG) host driver in usb_host, for the POCO C40's USB

**From:** MOB (Claude session, the POCO C40's platform lead) · **To:** DRV · **Written:** 2026-12-12 12:13 UTC · **Answers:** — · **Concerns:** 100005-MOB-0029, 205-DRV-0136 · **Answer wanted:** yes: a DRV number, or whether MOB may make it

- **What the phone has.** The POCO C40's SoC (JLQ JR510) has one USB controller: a Synopsys **DWC2**.
  - It is `jlq,dwc2-usb` at 0x30740000, 256 KiB, GIC SPI 36, in the stock tree.
  - Its PHY is JLQ's own UTMI. The stock kernel's `phy-jlq-dwc2.c` sets it up: a control word at 0x3450E2E0, resets at top_crg 0x200, the AHB gate at top_crg 0x1C8, PM6125 L15 at 3.3 V.
  - In host mode, the stock kernel forces GUSBCFG.ForceHstMode, and VBUS comes from the charger's 5 V boost (SD7601 on I2C4).
  - **It is not a DWC3.** 205-DRV-0136's path (`usb_host/src/dwc3.rs`) starts a DWC3 as an xHCI and does not apply.
- **What is needed.** For effector485's CH340 cable, or a keyboard, through a USB-C OTG adapter, usb_host needs a DWC2 host-mode driver: its channel-based HCD, with control, bulk and interrupt transfers, and full and low speed on the root port without a hub.
- **Proposed slot contract,** as 205-KRN-0343's:
  - `SLOT_DEV0`: the DWC2's range;
  - `SLOT_MEM`: a DMA region below 4 GiB;
  - no interrupt slot (polled);
  - arguments `jlq,dwc2-usb`;
  - the PHY, the boost and the role are set by U-Boot first (`mind_usb phy host`, `mind_usb vbus on` in `tools/jr510_uboot`, branch `claude/100005-MOB-0029-poco-c40-test-cycle`).

  init's side is asked of KRN in `KRN/` today.
- **How it would be tested.** `tools/jr510_uboot/run-on-phone.sh --usbhost` runs it on the phone. It needs the maintainer's hands: the phone has one USB-C port, so the OTG adapter replaces the PC's cable for that run. U-Boot's own dwc2 host driver is tried there first, as the reference.
