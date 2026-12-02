# 100004-KRN-0316 — `init` opens the H5's codec and starts `audio_gw` on it

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board run waits for the card's tree to enable the codec, MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0123](100004-DRV-0123-the-h5s-audio-codec.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.3

## Problem

DRV-0123 gave `audio_gw` a back end for the H5's codec and listed what `KRN` must give: the codec's and the DMA engine's pages, a DMA region below 4 GiB and uncached (100004-KRN-0304), and the writes only `init` can make: PLL_AUDIO, the codec's and the DMA engine's clocks and resets in the CCU, and the analog part's registers behind the PRCM's page.

## Plan

- **The values** move to `common/sunxi_codec_setup.rs` as DRV proposed; `tests/sunxi_setup_host.rs` checks them against `audio_gw/src/sunxi_codec.rs`'s `init` module.
- **The nodes:** `hardware::Nodes` keeps the codec (`allwinner,sun8i-h3-codec`), its analog part and the DMA engine; the `PLATFORM NODES` line names `CODEC`.
- **`codec_open`:** PLL_AUDIO's two writes; its lock read up to 10 times a millisecond apart, else `DID NOT LOCK` and not started; the clocks and resets (`OPEN`); the analog part's ten registers, each written in steps through the PRCM's page and checked as read back (a mismatch is logged). Every write is a `NODE_UPDATE`, logged by the kernel with its old and new value.
- **On a restart** the DMA engine and the codec go into reset first (`CLOSE`), as the gateway's kept region is used again.
- **The grants:** the codec's page in `SLOT_DEV0`, the DMA engine's in `SLOT_DEV1`, `AUDIO_DMA_BYTES` in `SLOT_MEM`; arguments `allwinner,sun8i-h3-codec reg=<base>`.
- **On aarch64** `audio_gw` starts only with the codec's node.

## Acceptance criteria

- [x] Host test `sunxi_setup_host`: `init`'s copy is DRV's.
- [x] `init` builds for both architectures.
- [x] QEMU: `audio_gw NOT STARTED: NO DEVICE` on aarch64; x86's sound suites unchanged. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2 with the codec's node enabled: the PLL locks, the analog registers read back as written, and a tone is heard on the line-out (MOB's or DRV's run). Not claimed until heard.

## Related

- [100004-KRN-0315](../issues-done/100004-KRN-0315-boot-images-sunxi-display-and-sunxi-ir.done): `audio_gw` on the aarch64 image.
- 100004-KRN-0304: uncached DMA regions.
- The Zero Plus2 profile: `audio_gw` with the DMA engine joins the memory TCB (no IOMMU).
