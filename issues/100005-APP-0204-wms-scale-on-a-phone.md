# 100005-APP-0204 — `wm`'s scale on a phone: even letters at 150 %, a 200 % that fits, Settings that reflow

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** MOB, for the maintainer's report on POCO release 21 ([100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md); `requests-APP.md`, "POCO touch launcher, shortcuts, sleep and new requests", third point) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer's report on POCO release 21 (720 × 1650):

- **150 % looks uneven.** `wm` draws each letter of its 8 × 16 font stretched to the cell, 12 × 24 at 150 %, by the nearest pixel (`glyph_cell` in `libmind/src/gfx.rs`). Every other column and row of the font is doubled, so strokes of the same letter come out one and two pixels wide.
- **200 % is not offered.** A scale is offered only if it leaves 84 × 26 cells (`wm/src/scale.rs`, `FEWEST`), the room Settings' fixed window needs. At 200 % the phone has 45 × 51 cells upright and 103 × 22 turned, so neither fits.
- **Target size follows the text.** The targets a finger must hit grow and shrink with the text's scale, which is a reading choice, not a touch one.

## Plan

1. **Even letters at any scale.** `wm` draws its text through glyphs of its own, made once for each cell size:
   - each pixel's coverage of the 8 × 16 font's pixels, blended between the letter's colour and its background;
   - so a stroke has the same weight wherever it falls.

   Integer scales stay exact copies. This is in `wm/`, so `glyph_cell` stays as KRN keeps it. A native 12 × 24 face would be sharper still, but only one with a licence THIRD_PARTY.md accepts; that choice is recorded here before it is made.
2. **Settings that reflow.**
   - Below 84 columns its two columns stack.
   - Below the rows it needs, it scrolls, with Apply and Cancel kept on the last line.

   `FEWEST` becomes the least Settings can reflow into. At 45 × 51 and at 103 × 22, 200 % is offered.
3. **A reason for a scale left out.** Settings names a scale that cannot fit and why: its cells, and the least it needs.
4. **Targets apart from the text.** In touch mode ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md)), a target's height comes from the screen's size, about 7 mm, whatever the text's scale. A larger text scale may make a target larger, never smaller.

## Acceptance criteria

- Host tests:
  - the glyphs at 150 %: a vertical stroke of the font has the same coverage in every row it crosses;
  - 200 % offered at 720 × 1650 and 1650 × 720;
  - Settings laid out at 45 × 51 and 103 × 22, with Apply and Cancel inside it;
  - the reason given for a scale left out;
  - a touch target's height at 100 % and at 200 %.
- A QEMU check at a phone-sized mode (720 × 1650 by `data/displays.txt`, MC-12.1: QEMU's screen, not the phone's): 200 % chosen in Settings, applied, and Settings still reachable.
- The phone: MOB's photo or the maintainer's word at 150 % and 200 %, recorded apart.

## Progress

**2026-12-16, plan items 2 and 3, on the tools track's branch (not landed).**
- **Settings reflows.** `settings::layout` places the window on the grid it has:
  - where 84 columns fit, as before, lower on a short grid, the background page scrolling to the chosen row;
  - on a narrower grid, the window's width with the pages' list above the page (in two columns where they fit), a rule under it, and the keys on two lines.

  A page's notes are broken at spaces to its width, and nothing is drawn below a page's last line.
- **The scales.** `scale::FEWEST` is now 40 × 20, the least Settings reflows into (`settings::LEAST`, 40 × 17) with the top bar and status line around it. 200 % is offered at 720 × 1650 (45 × 51 cells) and 1650 × 720 (103 × 22). The screen page names the first scale left out and why, for example "From 250%: 36 × 41 cells, short of the 40 × 20 Settings needs."
- **Host tests** in `tests/wm_host.rs`:
  - `settings_reflow_on_a_phone`: every page at 45 × 51, 103 × 22 and 40 × 20, nothing drawn outside the window, the keys shown, a page opened and a row changed by a tap, the last row scrolled into view;
  - `the_scale_follows_the_screen_and_settings`, updated to the offered scales at 40 × 20: 1280 × 800 now goes to 250 %, a MacBook Pro's 2880 × 1800 to 500 %.

  73 of 73 pass in this session's container. Nothing has run in QEMU or on the phone yet.

Still to do: plan item 1 (KRN's), plan item 4 with 0197's touch mode, and the QEMU check at a phone-sized mode.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
- [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done): wm's scale.
