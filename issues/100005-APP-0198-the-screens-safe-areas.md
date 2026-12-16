# 100005-APP-0198 — The screen's safe areas: `wm` and the shell keep clear of the notch and the rounded corners

**Type:** tools (`wm/`, `shell/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-…`, point 2; `APP/2026-12-13T1702Z-…`, point 2; `APP/2026-12-13T1826Z-MOB-poco-c40-auto-rotation-lock-menu-toggle.md`, point 2, on `internal-dev-messages`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The POCO C40's screen has rounded corners and a notch. `wm`'s top bar is partly hidden under them, and so would the shell's first line be. In the maintainer's words, a mode where the corners are not used is needed.

## Plan

1. **A board setting:** the insets of each edge and the corners' radius, in pixels of the screen as it is mounted. It lives in the board's settings beside `data/displays.txt`, so a board without one has no insets. MOB gives the POCO's values from its panel.
2. **The safe rectangle:** the screen less the insets, less the corners where a line's ends would reach into them. `wm` lays out its bars, its menus, its notices and the windows' edges inside it. The aquarium still fills the whole screen.
3. **Both orientations:** the insets turn with the screen ([100005-APP-0199](100005-APP-0199-portrait-and-landscape.md)).
4. **The shell's own screen** keeps its text inside the same rectangle.
5. **On or off:** `safe-area = on | off` in `data/wm.conf` and Settings, on by default where the board gives insets.

## Acceptance criteria

- Host tests of the safe rectangle for the POCO's insets in portrait and landscape: the bars and a menu inside it, a corner's arc not crossed by a line.
- A QEMU check with insets set by hand: the top bar's first cell below the top inset, and the shell's first line too.
- The phone: MOB's photo or the maintainer's word, recorded apart.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
