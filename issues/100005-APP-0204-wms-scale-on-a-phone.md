# 100005-APP-0204 — `wm`'s scale on a phone: even letters at 150 %, a 200 % that fits, Settings that reflow

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** the even letters alone: `glyph_cell` is in `libmind/src/gfx.rs`, KRN's ([requests-KRN.md](requests-KRN.md), "Even letters at a scale that is not whole"); the rest is `wm`'s · **Asked by:** MOB, for the maintainer's report on POCO release 21 ([100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md); `requests-APP.md`, "POCO touch launcher, shortcuts, sleep and new requests", third point) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer's report on POCO release 21 (720 × 1650):

- **150 % looks uneven.** Each letter of the 8 × 16 font is stretched to the cell, 12 × 24 at 150 %, by the nearest pixel: `tui`'s `Terminal` draws every cell of `wm`'s grid with `glyph_cell` (`libmind/src/tui/term.rs`, `libmind/src/gfx.rs`, both KRN's). Every other column and row of the font is doubled, so strokes of the same letter come out one and two pixels wide.
- **200 % is not offered.** A scale is offered only if it leaves 84 × 26 cells (`wm/src/scale.rs`, `FEWEST`), the room Settings' fixed window needs. At 200 % the phone has 45 × 51 cells upright and 103 × 22 turned, so neither fits.
- **Target size follows the text.** The targets a finger must hit grow and shrink with the text's scale, which is a reading choice, not a touch one.

## Plan

1. **Even letters at any scale**, asked of KRN, since `glyph_cell` and `Terminal` are theirs ([requests-KRN.md](requests-KRN.md), "Even letters at a scale that is not whole"):
   - each pixel takes its coverage of the 8 × 16 font's pixels, blended between the letter's colour and its background;
   - so a stroke has the same weight wherever it falls;
   - whole scales stay exact copies.

   APP checks it in `wm` at 150 % once it is in. A native 12 × 24 face would be sharper still, but only one with a licence THIRD_PARTY.md accepts, chosen with KRN and recorded here first.
2. **Settings that reflow.**
   - Below 84 columns its two columns stack.
   - Below the rows it needs, it scrolls, with Apply and Cancel kept on the last line.

   `FEWEST` becomes the least Settings can reflow into. At 45 × 51 and at 103 × 22, 200 % is offered.
3. **A reason for a scale left out.** Settings names a scale that cannot fit and why: its cells, and the least it needs.
4. **Targets apart from the text.** In touch mode ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md)), a target's height comes from the screen's size, about 7 mm, whatever the text's scale. A larger text scale may make a target larger, never smaller.

## Acceptance criteria

- Host tests:
  - 200 % offered at 720 × 1650 and 1650 × 720;
  - Settings laid out at 45 × 51 and 103 × 22, with Apply and Cancel inside it;
  - the reason given for a scale left out;
  - a touch target's height at 100 % and at 200 %.
- The glyphs at 150 %: KRN's test with its change (a vertical stroke of the font has the same coverage in every row it crosses).
- A QEMU check at a phone-sized mode (720 × 1650 by `data/displays.txt`, MC-12.1: QEMU's screen, not the phone's): 200 % chosen in Settings, applied, and Settings still reachable.
- The phone: MOB's photo or the maintainer's word at 150 % and 200 %, recorded apart.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
- [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done): wm's scale.
