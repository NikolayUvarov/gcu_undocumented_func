# 100004-KRN-0319 — The H5's flip: `init` lends `sunxi_display` the mixer, the TCON and back buffers from the frame pool

**Type:** kernel, `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board's test run is MOB's and the maintainer's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0125](100004-DRV-0125-a-tear-free-screen-on-the-h5.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.3

## Problem

DRV-0125's `sunxi_display` flips the H5's DE2 layer between U-Boot's GOP buffer and back buffers at vertical blank, so a frame is never shown half-drawn. Its request to `KRN`, items 1 to 5 and 7:
- mixer 0's first 16 KiB;
- the TCON TV's page, read-only if the kernel can lend MMIO so;
- a region of two 2560x1440 buffers (29,491,200 bytes), contiguous, below 4 GiB, uncached and kept;
- the arguments `allwinner,sun8i-h3-de2-mixer-0 fb=<GOP>`, and `test` for the board's check;
- no writes of `init`'s.

The kernel handed out DMA regions only from its 64 MiB arena, 16 MiB in all, so the region could not be made.

## Plan

- **The kernel:** a `PLATFORM_DMA` region over 8 MiB comes from the frame pool, wholly below 4 GiB (`frames::allocate_below`), up to 64 MiB in all. Regions up to 8 MiB stay in the arena under its 16 MiB. The region is zeroed and, where DMA is not coherent, written back from the cache, as before. `sysinfo`'s DMA figure stays the arena's. No ABI change: the call's contract (a contiguous region below 4 GiB, kept) is the same.
- **The nodes:** `hardware::Nodes` keeps `allwinner,sun8i-h3-de2-mixer-0` and `allwinner,sun8i-h3-tcon-tv`; the `PLATFORM NODES` line names `DE2`.
- **The grants:**
  - `SLOT_DEV0`: a 16 KiB window of the mixer's range;
  - `SLOT_DEV1`: the TCON's page. It is lent writable: an MMIO capability has no read-only kind. The driver only reads it, and the profile says so;
  - `SLOT_MEM`: `FLIP_BUFFERS` (2) buffers of the GOP's frame, each rounded to pages.
- **The arguments:** `allwinner,sun8i-h3-de2-mixer-0 fb=<the loader's framebuffer address>`, and ` test` when `link.conf` holds the word `display-test`.
- **Elsewhere** (the Zero 3 until DRV-0122's grants, QEMU): `NOT STARTED: NO DEVICE`.

## Acceptance criteria

- [x] Host test `nodes_host`: both nodes in the H5's tree, neither sharing a page; the window inside the mixer's range; the region's size.
- [x] The kernel and `init` build for both architectures.
- [x] QEMU on both architectures: every suite that boots passes; `sunxi_display NOT STARTED: NO DEVICE`. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2 with `display-test`: the region made, the driver's `TEST FLIP: BUFFER k SCANNED AFTER f FRAME STARTS` lines, six one-second flashes of colour bars seen by the maintainer. Not claimed until seen.

## Not in this task

- `display.wit` 1.6 (`offer-buffers`, `next-frame`, `BADGE_FLIP`) and the compositor's side, with APP.
- A read-only kind of MMIO capability, an ABI change.

## Related

- 100004-KRN-0315: the boot image. 100004-KRN-0304: uncached DMA. 100004-KRN-0313: the framebuffer non-cacheable.
