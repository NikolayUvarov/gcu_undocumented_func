# 100005-APP-0204 — `wm`'s scale on a phone: even letters at 150 %, a 200 % that fits, Settings that reflow

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** plan item 4's screen size in millimetres, [100005-KRN-0403](100005-KRN-0403-a-screens-size-in-millimetres.md) (`display.wit` 1.8; 0 for unknown, where 72 pixels stay); the even letters are in main ([100005-KRN-0391](100005-KRN-0391-even-letters-at-a-scale-that-is-not-whole.md), round 243) · **Asked by:** MOB, for the maintainer's report on POCO release 21 ([100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md); `requests-APP.md`, "POCO touch launcher, shortcuts, sleep and new requests", third point) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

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

**2026-12-16, plan item 1 seen in `wm` (the check written, not run yet).** KRN's coverage blend ([100005-KRN-0391](100005-KRN-0391-even-letters-at-a-scale-that-is-not-whole.md)) is in main since round 243, and this branch has main.
- **The check.** The wm suite's 150 % step now weighs every one-pixel stroke of the text in the top bar and Settings' Scale row, in a screen row wholly inside its font row, by each pixel's share between the cell's two colours (`stroke_weights` in `tests/qemu_smoke.py`). It asks for at least 20 strokes at even font columns and 20 at odd ones, each weighing 1.5 pixels across (± 0.12).
- **The measure itself,** on synthetic 12 × 24 screens of Settings' words drawn on the host: 191 strokes at even columns and 317 at odd ones weigh 1.5 each with the coverage blend, and 2.0 and 1.0 with nearest-pixel stretching, as before 0391.
- **The check ran.** It passed in the x86 `wm` suite. Each run was QEMU (TCG) at 1280 × 800 with 4 CPUs.
  - At 9719b5106 on the i9 (Effector, operation `20261216171549.136081031_000214`): "at 150% 392 one-pixel strokes at even font columns and 613 at odd ones each weigh 1.5 pixels across (1.50 to 1.50, 100005-KRN-0391)".
  - At 6d2b2ca56 in this session's container: the same line among 22 checks.
- Not yet: the phone's look at 150 % and 200 % (MOB, the maintainer).

**2026-12-16, plan item 4.** 100005-APP-0197's launcher already makes a target `TARGET_PX` (72) pixels high whatever the text's scale, and a target is at least one cell, so a larger text makes it larger, never smaller. 72 pixels are 7 mm on the POCO's 268 ppi panel only. No part of the system knows a screen's size in millimetres, so that is asked of KRN, which numbered it [100005-KRN-0403](100005-KRN-0403-a-screens-size-in-millimetres.md): it comes through `display.wit` 1.8, with 0 for unknown, where the 72 pixels stay.

**2026-12-23, the QEMU check at a phone's sizes.** `phone_check` in `tests/qemu_smoke.py`, run in the `tablet` suite (the gate's group "x86: keys, shell, tools") or alone with `--suites phone`:
- **What it does.** QEMU's VGA is asked for a phone's size through `data/displays.txt`, `wm` starts at 100 %, and Settings' screen page is reached by keys. → steps through the scales offered until 200 %. The check then holds that:
  - 200 % is applied at once, at 16 × 32 cells: 45 × 51 upright and 103 × 22 across;
  - it is kept in `data/wm.conf`;
  - the screen, read at that cell, shows the Scale row at 200 % and the keys;
  - Settings, closed, open again with their pages.
- **Across is 1648 × 720, not 1650 × 720.** QEMU's VGA rounds a width down to a multiple of 8, while OVMF gives the guest the 1650 asked, so every row of 1650 × 720 was shown sheared and could not be read. Why, with QEMU's source line: [knowledge/30-qemu-vga-widths.md](../knowledge/30-qemu-vga-widths.md). 1648 × 720 gives the same 103 × 22 cells at 200 %. 1650 × 720 itself stays covered by the host test `settings_reflow_on_a_phone`. The check now first asserts that QEMU's screen is the size the guest was given.
- **Evidence.** QEMU 8.2.2 (TCG, 4 CPUs, OVMF 2024.02) in this track's container, on the image of 19f42ed06's code (the check changes only the test script):
  - `--suites phone`: PASS, "720 × 1650: 45 × 51 cells; 1648 × 720: 103 × 22 cells";
  - `--suites tablet`, with the check in it: PASS, rc 0 (touch mode, the tablet's positions, then the phone sizes).
- These are QEMU's screens, not the POCO's panel (MC-12.1).

Left: plan item 4's millimetres (KRN-0403) and the phone's look at 150 % and 200 % (MOB, the maintainer).

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
- [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done): wm's scale.
