# 100004-KRN-0323 — `display.wit` 1.6: the compositor draws a flipping driver's frames (the H5's tear-free screen)

**Type:** IDL, `compositor`, `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the driver's loop is DRV's, the board's run MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0125](100004-DRV-0125-a-tear-free-screen-on-the-h5.md), item 6 · **Constitution:** MC-3.1, MC-3.11, MC-12.3, MC-12.4

## Problem

With 100004-KRN-0319's grants, `sunxi_display` can flip the H5's DE2 layer between the GOP buffer and back buffers at vertical blank. But only the compositor draws the screen, and it writes the one framebuffer the DE scans, so a large change still shows half-drawn. DRV proposed `display.wit` 1.6. KRN's answer is `ALL/…-KRN-display-wit-1-6-for-the-h5s-flip-…`: no `borrow<dma>` in the IDL, as `init` lends the region to both.

## Plan

- **`display.wit` 1.6.0:**
  - `offer-buffers(count, width, height, pitch)` hands the buffers over. It answers `bad-screen` when they are not the first screen's shape or do not fit the region, and `no-screen` without a region.
  - `next-frame(shown) -> u8` is a long call: answered with the buffer drawn, after which the compositor writes nothing to it.
  - Both are for a client badged `BADGE_FLIP` (5, `mind::display`), else `denied`. `screen-gone` from it ends the flip.
- **`compositor/src/flip.rs`, the bookkeeping:**
  - each buffer's damage (rows' changed columns), a frame count and the frame each buffer holds;
  - the buffer drawn next is the one after the shown, and never the one handed over;
  - a frame is drawn only when one came since the shown buffer's.
- **The compositor:**
  - while flipping, what changed goes to the damage, not to the framebuffer;
  - the marks are not drawn on the framebuffer: their corner is damage in every buffer while they come and go, and they are drawn into each buffer as it is drawn;
  - a waiting `next-frame` is answered once a frame is there;
  - the driver's end (`alive`), `screen-gone` or a new offer brings buffer 0 up to date and ends the flip.
- **`init`:**
  - the compositor gets a copy of `sunxi_display`'s region in `SLOT_FLIP` (7), made when the compositor starts, as it starts first, with its quota raised to map it;
  - `sunxi_display` gets a compositor client badged `BADGE_FLIP` in `SLOT_DISPLAY`.

## Acceptance criteria

- [x] Host test `compositor_flip_host`, against a model of the buffers:
  - each buffer drawn shows the frame, for 2 to 4 buffers, and is never the one scanned;
  - no frame is drawn while nothing changed;
  - a flip not made releases its buffer;
  - the marks' corner is damage in every buffer;
  - an offer fits the screen and the region.
- [x] `idl_host`, `idl_fuzz_host`, `display_host`, `display_screen_host`, `tests/idl_test.py`, and `mind_idl.py --check`.
- [x] The compositor and `init` build for both architectures.
- [x] QEMU on both architectures: every suite that boots passes. Without the H5's nodes there is no region and no flip, so the compositor's path is the one before. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2, with DRV's loop:
  - `FLIP BY PID n: THE FRAMEBUFFER AND 2 BUFFERS OF 2560X1440`;
  - the driver's flips;
  - `wm`'s moving background with no tear, judged by the maintainer.

  Not claimed until seen.

## Related

- 100004-KRN-0319: the grants and the region. 100004-KRN-0313: the framebuffer non-cacheable. 213-KRN-0272: second screens, 1.3.
