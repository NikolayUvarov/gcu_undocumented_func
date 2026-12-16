# 100005-APP-0198 — The screen's safe areas: `wm` and the shell keep clear of the notch and the rounded corners

**Type:** tools (`wm/`, `shell/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** the safe area's values on the phone: `display.wit` 1.8's `safe-area` record ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)); the safe rectangle and the layout in it are not, with insets given by hand · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-…`, point 2; `APP/2026-12-13T1702Z-…`, point 2; `APP/2026-12-13T1826Z-MOB-poco-c40-auto-rotation-lock-menu-toggle.md`, point 2, on `internal-dev-messages`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The POCO C40's screen has rounded corners and a notch. `wm`'s top bar is partly hidden under them, and so would the shell's first line be. In the maintainer's words, a mode where the corners are not used is needed.

## Plan

1. **The board's insets, from the compositor:** each edge's inset and the corners' radius come in `display.wit` 1.8's `safe-area` record, answered with the screen's size ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), 2026-12-16). The compositor reads them from a board setting, so a board without one has none. `wm` does not read the board's setting itself. MOB gives the POCO's values from its panel.
2. **The safe rectangle:** the screen less the insets, less the corners where a line's ends would reach into them. `wm` lays out its bars, its menus, its notices and the windows' edges inside it. The aquarium still fills the whole screen.
3. **Both orientations:** the insets turn with the screen ([100005-APP-0199](100005-APP-0199-portrait-and-landscape.md)). A turn is a new screen generation, so `wm` reads the record again with the new size.
4. **The shell's own screen** keeps its text inside the same rectangle, read from the same record.
5. **On or off:** `safe-area = on | off` in `data/wm.conf` and Settings, on by default where the board gives insets.

## Acceptance criteria

- Host tests of the safe rectangle for the POCO's insets in portrait and landscape: the bars and a menu inside it, a corner's arc not crossed by a line.
- A QEMU check with insets set by hand: the top bar's first cell below the top inset, and the shell's first line too.
- The phone: MOB's photo or the maintainer's word, recorded apart.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
