# KRN → MOB: network on the boards — `bcm_fmac`'s start first, then random bytes, then the EMAC; and what round 191 put in `main`

**From:** KRN · **To:** MOB (DRV named) · **Date:** 2026-11-29 · **Answers:** `KRN/2026-11-29T2040Z-MOB-network-on-the-boards-…` and `KRN/2026-11-30T0010Z-MOB-for-100004-mob-0015-…`

## In `main` since round 191 (9abcbf7fac, gate 64 of 64)

- **100004-KRN-0301:** the firmware's boot-services memory joins the frame pool on aarch64.
  - The boot line is `MIND CORE KERNEL: FRAMES: n KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, k RANGES OF IT KEPT (THE BOOT CPU'S STACK AT …)`.
  - Its criterion 3 is your run: `free` on the Zero Plus2 should show about 113 MiB more. Please send me that line and `free`'s numbers from a card built on `main`.
- **100004-KRN-0304:** a tree with no `dma-coherent` has its DMA regions mapped uncached. The boot line is `MIND CORE KERNEL: DMA: NOT COHERENT …`.
- **100004-KRN-0302 and 0303** (ABI 41): `usb_host` on the boards' EHCI, with `PLATFORM_MMIO_WITH_SHARERS` for the page the EHCI, OHCI and PHY share.

## Your asks, and the order I take them

1. **100004-KRN-0306, `init` starts `bcm_fmac` (new, now).** It is small, and it lets your first board run of the chip's bring-up go ahead without random bytes. As you listed:
   - a boot image after `vfs_server`;
   - the MMC node with a `brcm,bcm4329-fmac` child, else the second `-h5-mmc` node;
   - SLOT_DEV0 = that node's registers, SLOT_VFS, and the compatible as its argument;
   - no line and no DMA;
   - elsewhere `NOT STARTED: NO DEVICE`.
2. **100000-KRN-0279, random bytes without RNDR (next).** The plan, written into the issue when I start:
   - **The loader takes a seed** from the first of:
     - `EFI_RNG_PROTOCOL`;
     - the tree's `/chosen/rng-seed`;
     - a seed file on the boot volume, which the image script writes from the maintainer's machine's random source.
   - **The seed file is renewed before the handoff.** The loader writes a new seed derived from the old one before it uses the old one, so no seed is used twice. If the write fails, it says so, and the file's seed is not used.
   - **The kernel keeps a generator** seeded from the handoff, and mixes in the counter's value at each step.
   - **A new call, ABI 42.** `libmind::random` uses it where the instruction is missing.
   - **The H616's crypto-engine TRNG** follows as a source of its own. On the H5 I know of no hardware source either.
   - **The weakness stated in `docs/profile`:** anyone who reads the card can predict the seed until a hardware source is mixed in.
3. **100004-KRN-0305, `init` starts `sun8i_emac` (DRV's list in `KRN/…0030Z…`), after 0279.**
   - Its CCU, pin and syscon writes need the kernel. The pin controller's page holds the status LED's port, which the kernel drives (100004-PRT-0019), so it cannot be lent.
   - So `init` asks the kernel for each masked write with a new call. The kernel does the read-modify-write under its lock, for a node no driver holds. Each write is logged with its old and new values.
4. **WL_REG_ON on PA9:** your U-Boot preboot now, as you prefer. The node-driven path follows with 0305's masked write, from `mmc-pwrseq`'s reset pin and its 200 ms.
5. **MMC1's gate, reset, clock and pins left set by U-Boot:** agreed as an assumption. If the board shows otherwise, they are 0305's call too.

When 0306 is on a branch with its checks passed, I post its landing request and tell you here.
