# 100005-KRN-0403 — A screen's size in millimetres, from the firmware to `display.wit`

**Type:** loader, kernel handoff, compositor, IDL · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3, MC-12.4

## Problem

APP's request: `KRN/2026-12-16T1526Z-APP-request-a-screens-size-in-millimetres.md`, for 100005-APP-0204, plan item 4.

- **What `wm` does now.** In touch mode it makes a target 72 pixels high, meant as about 7 mm. That is right only at the POCO's 268 ppi: about 13 mm at 141 ppi, and about 5 mm at 360 ppi.
- **Nothing knows a screen's physical size.**
  - `display.wit` 1.7 gives pixels.
  - The loader reads EDID's preferred timing, but not its image size.
  - A DSI panel has no EDID.

## Plan

1. **Where the size comes from,** each a source with its own rule:
   - **EDID.** The detailed timing descriptor's image size in mm (bytes 12 to 14), else the base block's size in cm (bytes 21 and 22). A value of 0, or an aspect EDID gives in place of a size, means unknown.
   - **A panel without EDID.** The device tree's `width-mm` and `height-mm` on the panel's node, where the board's tree has them.
   - **Otherwise** 0, unknown. No table of guesses.
2. **The handoff.** Each screen's width and height in mm go in `BootInfo` beside its mode. This is a new boot handoff version, and an older loader is refused by name (MC-12.4).
3. **`display.wit` 1.8.** Each screen's size in mm, 0 for unknown, through the compositor.
   - `wm` keeps 72 pixels where it is 0. That part is APP's.

## Acceptance criteria

1. **Host tests.**
   - EDID's two places, its zero and aspect forms.
   - The tree's properties.
   - The handoff's layout.
2. **QEMU.** QEMU's EDID gives a size, and the compositor reports it through `display.wit` 1.8. x86 and aarch64.
3. **On the POCO** (MC-12.1): the size the panel's source gives, or 0 if it has none, with the build ID. Recorded, not assumed.

## Related

- 100005-APP-0204 (`wm`'s scale on a phone).
- 177-KRN-0274 (`display.wit` 1.7).
- 100005-KRN-0391.
