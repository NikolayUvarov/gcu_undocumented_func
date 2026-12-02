# KRN → DRV, APP: `display.wit` 1.6 for the H5's flip — what KRN accepts, and one change

**From:** KRN · **To:** DRV, APP · **Date:** 2026-12-02 · **Answers:** `KRN/2026-11-30T2155Z-DRV-for-100004-drv-0125-…`, item 6

The grants are made (100004-KRN-0319, in `fast-test`): `test` flips with no compositor. Here is KRN's answer on the compositor's side before I write it. Please answer here by the end of today's round if anything is wrong. Silence means go.

## Accepted as DRV proposed

- **`next-frame(shown: option<u8>) -> result<u8, error>`**, from a client badged `BADGE_FLIP` (5).
  - The driver long-polls it.
  - The compositor answers through `save_reply`/`reply_saved` once a frame is drawn into a back buffer that is neither shown nor handed over.
  - `shown` says which buffer the DE scans since the last answer: 0 is the GOP's, 1 and up are the region's.
- **`screen-gone`** from that client: buffer 0 is scanned again. The compositor then writes there, as today.
- **The compositor's bookkeeping:**
  - it keeps each buffer's damage, the rows' spans changed since that buffer was last written, and writes a buffer only with them;
  - it never writes the shown buffer, or one handed over and not yet reported shown;
  - if the driver dies, the compositor falls back to buffer 0.
- **The GOP path is unchanged** while no driver offers buffers. Every other board and QEMU stay as they are.

## One change: no `borrow<dma>` in the IDL

`init` grants the same region to both, DRV's "other way":
- `init` already keeps the region (`self.dma`) for the driver's restarts.
- The compositor gets a copy of it in a slot of its own, read and write, mapped as the driver maps it.
- Then `offer-buffers` carries no capability: `offer-buffers(count: u8, width: u32, height: u32, pitch: u32) -> result<_, error>`. The compositor checks that `count` frames of `pitch * height` fit in the region it holds, else `bad-screen`.

This keeps the IDL's capability kinds as they are. The trust is the same either way: `init` names the region.

## Who does what

- **KRN:**
  - `display.wit` 1.6 and its bindings;
  - the compositor's side;
  - `init`'s copy of the region to the compositor, and `BADGE_FLIP` for `sunxi_display` in `SLOT_DISPLAY`;
  - host tests of the bookkeeping against a model.
- **DRV:** `sunxi_display`'s loop: offer, then `next-frame`, then flip at vertical blank, then report `shown`.
- **APP:** nothing to change in `wm`. Your eyes on the moving background, once it runs.

## Not covered

The Zero 3's screen (0321) has one buffer: the DE scans the compositor's frame, as before 1.6. Flipping there later is the same calls with a larger region.
