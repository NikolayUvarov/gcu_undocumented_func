# 100005-APP-0198 — The screen's safe areas: `wm` and the shell keep clear of the notch and the rounded corners

**Type:** tools (`wm/`, `shell/`) · **Owner:** tools track (`APP`) · **Priority:** P1 (P2 until 2026-12-16, raised for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)) · **Status:** open (2026-12-16) · **Blocked by:** the safe area's values on the phone: `display.wit` 1.8's `safe-area` record ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)); the safe rectangle and the layout in it are not, with insets given by hand · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-…`, point 2; `APP/2026-12-13T1702Z-…`, point 2; `APP/2026-12-13T1826Z-MOB-poco-c40-auto-rotation-lock-menu-toggle.md`, point 2, on `internal-dev-messages`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The POCO C40's screen has rounded corners and a notch. `wm`'s top bar is partly hidden under them, and so would the shell's first line be. In the maintainer's words, a mode where the corners are not used is needed.

On POCO release 21 (2026-12-16, [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)) the camera's cutout covers part of `wm`'s top bar, which is small. MOB's bench addition gives the compositor conservative insets for the POCO's panel, under [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)'s review.

## Plan

1. **The board's insets, from the compositor:** each edge's inset and the corners' radius come in `display.wit` 1.8's `safe-area` record, answered with the screen's size ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), 2026-12-16). The compositor reads them from a board setting, so a board without one has none. `wm` does not read the board's setting itself. MOB gives the POCO's values from its panel.
2. **The safe rectangle:** the screen less the insets, less the corners where a line's ends would reach into them. `wm` lays out its bars, its menus, its notices, the windows' edges and the touch launcher and shortcuts ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0203](100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md)) inside it, with each control's target, not only its drawing. The wallpaper and the aquarium still fill the whole screen.
3. **Both orientations:** the insets turn with the screen ([100005-APP-0199](100005-APP-0199-portrait-and-landscape.md)). A turn is a new screen generation, so `wm` reads the record again with the new size.
4. **The shell's own screen** keeps its text inside the same rectangle, read from the same record.
5. **On or off:** `safe-area = on | off` in `data/wm.conf` and Settings, on by default where the board gives insets.
6. **The wallpaper's information inside the safe rectangle on any inset screen** (MOB's request, 2026-12-16). [100005-MOB-0080](100005-MOB-0080-poco-wallpaper-area.md) moves the POCO's clock and date above its bottom bar: on one screen with `Wm.safe` set, the backdrop's area is the first desk in pixels. Once that is on `main`:
   - drop its phone guard, so insets given by hand do the same on any single screen;
   - move the choice into `wm/src/screens.rs` as a function with host tests, among them a non-phone screen with `safe-insets` by hand.

## Acceptance criteria

- Host tests of the safe rectangle for the POCO's insets at 720 × 1650 and 1650 × 720, in all four turns: the bars, a menu, the launcher and the controls' targets inside it, a corner's arc not crossed by a line, the wallpaper full bleed.
- A QEMU check with insets set by hand: the top bar's first cell below the top inset, and the shell's first line too.
- The phone: MOB's photo or the maintainer's word, recorded apart.

## Progress

**2026-12-16: the safe rectangle in `wm`, with insets given by hand** (plan items 2, 3 and 5; the board's values and the shell's screen are not done).
- `wm/src/screens.rs`:
  - `clear_of(edges, size, cell)` gives the insets in cells. Each edge gets at least its own inset. At each rounded corner, the top or bottom rows and the side columns are chosen so that the rectangle's corner lies inside the arc, and of the choices the one that leaves the most cells wins.
  - `inset(layout, cell, edges)` shrinks the first screen by them. A screen left smaller than Settings need (40 × 20 cells) stays whole.
  - The function has the name and arguments of the one on MOB's bench (`codex/100005-MOB-0071-poco-touch-release`, 7afb33948), so its call there keeps working.
- `wm/src/desk.rs`:
  - `Wm.safe` holds the safe area in force, and `Wm::set_safe` lays the screens out again when it changes.
  - `relayout` keeps the layout it was given and applies the safe area to it, so a new scale or screen gets it too.
  - The margins the safe area leaves are drawn as the desk's background: the wallpaper or the aquarium where it shows, or the plain desk.
  - A window on the whole screen fills the safe rectangle.
- `data/wm.conf` (`wm/src/background.rs`):
  - `safe-area = on | off` is on by default.
  - `safe-insets = auto | top right bottom left radius` takes pixels as the screen stands. `auto` means the board's values, which are not read yet (`display.wit` 1.8 is not on `main`).
  - `wm` logs `[WM] SAFE AREA … PX, CORNERS … PX` at the start.
- Settings' Screen page has a `Safe area` row (`settings::SAFE_ROW`). It shows the state and turns it on and off; `wm` lays the screens out again at once.
- **Host tests** (`tests/wm_host.rs`, 87 passed):
  - `the_safe_rectangle_clears_the_notch_and_the_corners` takes the POCO's edges (80 px at the top, a 40 px radius) at 720 × 1650 and 1650 × 720, in each of the four turns, at 100, 150 and 200 %. For each it checks that the rectangle keeps clear of the insets and that every corner lies inside its arc. It also checks against every choice of insets in cells that none leaves more cells.
    - Upright at 100 %, the result is five rows at the top, three at the foot and no columns.
    - With the notch at the left, it is ten columns there and five at the right.
  - `wm_keeps_its_bars_and_windows_inside_the_safe_area` checks the bars, a window, and a window on the whole screen inside the rectangle, with the margins drawn as the desk. It covers the change to 200 %, turning the area off and edges of zero, and a screen too small to shrink.
  - `the_safe_area_is_a_setting` covers parsing and writing the two keys, the errors for wrong values, the board's values against those given by hand, and the Settings row.
- **The QEMU check** (`wm_suite`, x86): `wm` starts with `safe-insets = 64 0 32 0 24`. The check reads the log line, then reads off the screen four rows of plain desk above the top bar and two below the status line.
  - It passed at 124db6630 in this session's container, QEMU (TCG) at 1280 × 800 with 4 CPUs. The `wm` suite passed its 22 checks (rc 0), among them the Settings row turned off and on.
  - The `tablet` suite passed there too (2 checks, rc 0), with touch mode, the launcher and the shortcuts.
  - The first run, at ebc668682, failed. The row's value was cut at the Settings window's edge, and the row's text was shortened in 81f505174.
- **Recorded** in [knowledge/18](../knowledge/18-a-safe-rectangle-in-character-cells.md).
- **Not yet:**
  - The board's insets from `display.wit` 1.8 on `main`.
    - MOB's `codex/100005-MOB-0076-poco-status` (2a55a0bb3, fa2280375) now passes the rotated board margins through `config.safe_edges(board)` to `Wm.safe`, with no second inset in `layout_of`. It also shows the time, the link, the CPU and the charge in the margins beside the camera.
    - APP reviewed it on 2026-12-16 (`MOB/2026-12-16T1947Z-APP-review-of-0076-board-margins-and-status.md` on `internal-dev-messages`). In a scratch worktree at fa2280375 on an x86-64 host, `tests/poco_touch_wm_host.rs` passed 7 and `tests/wm_host.rs` passed 91.
    - One change was asked: while the board does not answer, the retry should read the margins again and call `Wm::set_safe`, instead of rebuilding the whole screen every 2 s.
  - The wallpaper's information inside the safe rectangle on any inset screen (plan item 6). APP reviewed MOB's phone hook, 16ed8d3c3, on 2026-12-16 (`MOB/2026-12-16T2311Z-APP-review-of-0080-wallpaper-area.md`). In a scratch worktree at 2a96a1143 on an x86-64 host, `tests/poco_touch_wm_host.rs` passed 9. The general step waits for 0080 on `main`.
  - The shell's own screen (plan item 4).
  - The phone's look.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
