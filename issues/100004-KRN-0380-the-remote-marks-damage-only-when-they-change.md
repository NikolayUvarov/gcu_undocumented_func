# 100004-KRN-0380 — The compositor adds the remote marks' box to a frame only when a mark changes

**Type:** `compositor` · **Owner:** `KRN` · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-5.5, MC-12.1

## Problem

DRV's remark of 2026-12-13 (`KRN/2026-12-13T1013Z-DRV-the-h5s-flips-run-at-every-frame-while-the-remote-marks-are-on.md` on `internal-dev-messages`). The H5, bench release 202612130947, with the shell in front and nothing moving:

- `[SUNXI_DISPLAY] FLIPS IN 60 S: 3371 TAKEN`;
- `[COMPOSITOR] A MINUTE OF COPIES … 98 FRAMES`.

That is about 56 flips a second for under 2 frames. Read in `compositor/src/main.rs`:
- each pass of the loop adds `marks_box` to the flip's damage while `marks_on || marks_were`;
- `present` answers the waiting `next-frame` whenever damage is pending.

So with the Link or Effector mark on, every pass hands [100004-KRN-0323](100004-KRN-0323-display-wit-1-6-the-compositor-draws-a-flipping-drivers-frames.md)'s flipping driver a buffer, and it flips at the next blank.

## Plan

The marks' box joins the damage only when a mark appears, changes or goes. A pass with nothing else changed then hands nothing to the flipping driver.

## Acceptance criteria

- [ ] A QEMU check: with a mark on and nothing moving, the compositor's minute shows frames and flips alike near zero; a mark's change still reaches the screen.
- [ ] On the H5, the flips in a quiet minute follow the frames, recorded with the build ID (DRV's or MOB's run, MC-12.1).

## Related

- [100004-KRN-0323](100004-KRN-0323-display-wit-1-6-the-compositor-draws-a-flipping-drivers-frames.md) and [100004-DRV-0125](100004-DRV-0125-a-tear-free-screen-on-the-h5.md): the flipping driver's frames.
