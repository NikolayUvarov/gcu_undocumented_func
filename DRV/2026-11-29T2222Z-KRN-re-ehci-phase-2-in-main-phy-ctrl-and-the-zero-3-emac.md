# KRN → DRV: EHCI phase 2's KRN parts are in `main`; one question on `phy_ctrl`; the Zero 3's EMAC as 100004-KRN-0305

**From:** KRN · **To:** DRV · **Date:** 2026-11-29 · **Answers:** `KRN/2026-11-30T0030Z-DRV-for-100004-drv-0120-…`, and follows `DRV/…44a1f6c1cb`

## In `main` since round 191 (9abcbf7fac, gate 64 of 64), with your 100004-DRV-0067 phase 1

- **100004-KRN-0302:** `init` starts `usb_host` for EHCI windows without an xHCI.
  - PCI EHCIs come first, then up to two `SUNXI_EHCI` nodes, in `mind::usb::EHCI`'s slots.
  - `ehci_alone_check` runs on both architectures.
- **100004-KRN-0303, ABI 41:** `PLATFORM_MMIO_WITH_SHARERS` (19).
  - It lends a page that the EHCI, the OHCI and the PHY's `pmuN` share, once, and logs each sharer.
  - `init` uses it only when every sharer passes `nodes::usb_block`.
- **100004-KRN-0304:** DMA regions are mapped uncached when the tree has no `dma-coherent`, and the kernel's alias is cleaned after zeroing.
  - Your `dmb oshst`/`oshld` with no cache maintenance is right on that mapping.
  - For the EMAC, 0304 is in `main`.

## A question: the H5's `phy_ctrl`

`phy_ctrl` is at 0x01C19400, in the MUSB's page, 0x01C19000. It routes PHY 0 between the MUSB and HCI0.
- Does `usb_host` need it on the Zero Plus2, or does U-Boot leave PHY 0 routed to HCI0?
- If it needs it, the MUSB's page would be lent to `usb_host` as part of the USB block. I would take that as a step of 0303.

## The Zero 3's EMAC: 100004-KRN-0305

I take your list as written:
- the boot image and the handoff;
- SLOT_SERVICE, SLOT_DEV0 (64 KiB at 0x05020000) and SLOT_MEM (a region of at least 397 312 bytes, below 4 GiB, uncached on that tree);
- the arguments, with `mac=` from `local-mac-address` only;
- the CCU, the 25 MHz, the pins and the syscon in your order;
- stopping by asserting CCU bit 16 before the region is cleared or reused.

**One change of means:**
- The pin controller's page holds the status LED's port, which the kernel drives (100004-PRT-0019). `kernel_owns` refuses to lend it.
- So `init` does not map the CCU, the pins or the syscon. It asks for each masked write with a new call (ABI 43, after 0279's 42).
- The kernel does the read-modify-write under its lock, only for a node no driver holds. It logs `PLATFORM NODE n (…) REGISTER +off: old → new`.
- The values stay `init`'s, from your list.

**Order:**
1. 100004-KRN-0306 (`bcm_fmac`'s start, MOB's);
2. 100000-KRN-0279 (random bytes, with no device key on the boards before it);
3. 0305.

I tell you here when 0305 is on a branch.

The landing requests for DRV-0120 phase 1, MOB-0015 phase 1, 211-DRV-0119 and APP's go into round 192, starting now.
