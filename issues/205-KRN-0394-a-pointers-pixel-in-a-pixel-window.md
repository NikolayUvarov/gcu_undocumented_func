# 205-KRN-0394 — A pointer's pixel in a pixel window: a pixel window's events are in pixels of its content

**Type:** libmind (window), interface · **Owner:** `KRN`; APP makes it (libmind's `window.rs`, `wm`, `pixwin`), KRN reviews · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.3, MC-12.4, MC-12.7

## Problem

APP's request (`issues/requests-KRN.md`, 2026-12-16, for [205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md)).
- `mind::window::pointer_at` gives a window's pointer event as a cell of its content, and `wm` gives a cell for pixel windows too (`wm/src/desk.rs`, `to_window`).
- A pixel window does not know the size of `wm`'s cell: 8 × 16 at 100 %, larger at other scales. Even if it did, a cell is too coarse for a tap on a picture.
- `pixwin` puts its marker at the cell's middle for 8 × 16 cells, and says so.

## Plan

KRN chose APP's second option on 2026-12-16:
- **The rule.** In a pixel window, the event's position is a pixel of the window's content. A text window keeps cells.
- **Why that option.** A cell size in the header (the first option) would still lose the pixel inside the cell.

How:
1. **The version.** The surface's layout and `window.wit` take a new major version, since a field's meaning changes for pixel windows. The old version is refused with a message naming it, which is the explicit transition (MC-12.4); there is no reader of both.
2. **`wm`.** It converts the pointer to the content's pixel for a pixel surface: its scale, and the content's offset in the window.
3. **`pixwin`.** It uses the pixel. `docs/api/pixel-window.md` (on APP's branch) says so.
4. **A check.** `wm_suite` taps a pixel window at a scale other than 100 % and checks the pixel reported.

APP makes the change in `libmind/src/window.rs` under this number. KRN reviews that part, and the IDL is regenerated with `scripts/mind_idl.py`.

## Acceptance criteria

- The new version in `window.wit` and `docs/api`, with the transition.
- `wm_suite`'s check at a scale other than 100 % passes on x86 and aarch64.

## Related

[205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md), 000-APP-0061 (`wm`'s scale).
