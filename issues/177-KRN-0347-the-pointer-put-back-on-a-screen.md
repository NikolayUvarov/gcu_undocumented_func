# 177-KRN-0347 — The pointer put back on a screen: `libmind`'s `pointer_to`

**Type:** `libmind` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-11: in `main` since round 222; waits for APP's `wm` to call it) · **Blocked by:** — · **Roadmap:** track G / [177](177-display-output.md) (step 2) · **Constitution:** MC-5.1

## Problem

APP asked for this on 2026-12-10 (`requests-KRN.md`, 006eb88a6), for [177-APP-0094](177-APP-0094-wm-over-several-monitors.md) on [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md)'s `display.wit` 1.7.

- On a lent desk `wm`'s grid covers the whole desk, so `libmind`'s pointer moves over all of it (`input.rs`, `pointer_area_cells`).
- Screens of different sizes leave parts of the desk that no screen shows. The Ryzen's DP-2 at 2560 × 1600 beside a 1366 × 768 monitor, tops aligned, leaves 1366 × 832 pixels below the small one. The pointer goes there and is not seen.
- `libmind` keeps the pointer's place in `POINTER_X` and `POINTER_Y`, and only `pointer_area_cells` sets them, to the middle. `wm` cannot put the pointer back. If `wm` drew it elsewhere without moving `libmind`'s, the two would part.

Seen in the code, not yet on a machine.

## Plan

1. `mind::input::pointer_to(x, y)`: sets the pointer of the screen to pixel (x, y) of the grid, kept within the area as a move is. `pointer_pixel` then gives that pixel (once a pointer event came, as before), and the next pointer event moves on from it.
2. It does not change how far the last event moved the pointer (`Pointer`'s `dx`, `dy`): putting it back is not an event.
3. `wm` calls it after a move that ends where no screen shows, with the nearest pixel of a screen, so the pointer slides along the edge. That part is APP's, in 177-APP-0094.

No ABI or IDL change.

## Acceptance criteria

1. `pointer_to` in `libmind`, as in the plan; every program builds on x86 and aarch64 without new warnings.
2. The gate is green with it.
3. APP's `wm` uses it in 177-APP-0094; the pointer kept on the screens is APP's check there, not this task's.

## Progress

- **2026-12-10:** `pointer_to` made on `claude/177-KRN-0347-pointer-to`; `wm` builds with it for x86 and for aarch64 without warnings. No host test reaches `input.rs` (it calls the kernel), so its behaviour is checked by APP's `wm` (criterion 3).

- **2026-12-11:** in `main` since landing round 222 (b11537e94), its gate green (63 groups; two passed when run again alone). Criteria 1 and 2 met; criterion 3 is APP's `wm`.

## Related

- [177-APP-0094](177-APP-0094-wm-over-several-monitors.md): `wm` over several monitors, which calls it.
- [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md): the desk over all the screens.
