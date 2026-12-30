# 100005-KRN-0391 — Even letters at a scale that is not whole: `glyph_cell` blends by coverage

**Type:** libmind (gfx) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (in `main` since 2026-12-16; APP's check at 150 % and the phone's run left) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-5.5, MC-12.1

## Problem

APP's request (`issues/requests-KRN.md`, 2026-12-16, for [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md); the maintainer's report on POCO release 21 in [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)).
- At 150 %, `wm`'s letters are uneven. `Screen::glyph_cell` (`libmind/src/gfx.rs`) stretches the 8 × 16 font to a 12 × 24 cell by the nearest pixel, so every other column and row is doubled: a one-pixel stroke comes out one or two pixels wide.
- `tui`'s `Terminal` draws every cell with it, so `wm` cannot draw its letters otherwise.

## Plan

1. When the cell is not a whole multiple of 8 × 16, each pixel of the cell is the letter's colour and the background's mixed, channel by channel, by the lit share of the font area it covers. A pixel covers at most two of the font's columns and two of its rows, as the cell is never smaller than the font.
2. The weights for a cell size are worked out once, as one table of columns and one of rows, and kept for the next cell of that size.
3. A whole multiple stays an exact copy. `background: None` keeps drawing only the lit pixels, those more than half covered.

## Acceptance criteria

- A host test: at 12 × 24 every one-pixel stroke of the font has the same total weight across its width; whole multiples equal the old copy byte for byte.
- APP's check in `wm` at 150 % in QEMU, and on the phone through MOB, recorded in 100005-APP-0204.

## Related

[100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md), [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md).

## Progress (2026-12-16, KRN)

- In main since round 243 (91e1d56e1; gate r243f on candidate 70e9be57ac32, every group of `scripts/ci_local.sh --list` green on acc1, acc2, x32 and x32-2, no rerun).
- **Still open.** APP's check in `wm` at 150 % and the phone's run, recorded in 100005-APP-0204.
