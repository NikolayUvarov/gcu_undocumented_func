# 215-APP-0162 — `wm` in a browser tab: `pointer = none`, and a move of the pointer drawn alone

**Type:** tools (`wm`) · **Owner:** tools track (`APP`) · **Priority:** P2 (the maintainer's word that the pointer lags badly in the tab) · **Status:** in progress · **Blocked by:** — · **Main task:** [215](215-mind-core-in-a-browser-tab.md), for [215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-12.1

**Recorded by:** the tools track, 2026-11-29, from PRT's request in `issues/requests-APP.md` ("`wm` in a browser tab: `pointer = none`, and what a pointer move costs") and its message `APP/2026-11-28T2112Z-PRT-request-wm-in-a-browser-tab-pointer-none-and-a-moves-cost.md`.

## Problem

- **Seen by PRT** in headless Chromium, the desktop up and still, the emulator at about 50 million instructions a second:
  - `wm` drew its pointer 0.4 to 0.6 s behind a mouse moving 60 times a second;
  - after the last move, 315 ms later.
- **Why, read from the code:**
  - every input marked the desk to be laid out again;
  - so a move drew the whole grid, the background under the old pointer, and every pixel window whole, before the pointer;
  - then `wm` slept up to 30 ms.
- **The tab shows the browser's own pointer** (215-PRT-0018), so two pointers show, `wm`'s late.

## Plan

1. **`pointer = none`** in `data/wm.conf`: no pointer drawn, its events still taken.
   - Its size is 0 × 0, so nothing of it is drawn or repaired.
   - It is kept and written back; Settings' Pointer row steps to it after the largest size; the log says `[WM] POINTER: NONE DRAWN, ITS EVENTS TAKEN (pointer = none)`.
   - `web/wm.conf` (PRT's) sets it for the tab.
2. **A move drawn alone.**
   - A move with no button changed, no wheel, an `Action::Redraw`, and `Wm::moved_alone`: in no menu, dialog, drag or placement, and neither from nor onto the top bar, whose items light under the pointer.
   - Such a move lays nothing out again. Only the pointer is drawn: the pixels it covered are put back, those at its new place kept, and it is drawn there.
   - With `pointer = none` a move then draws nothing at all.
   - Anything else is drawn as before.
3. **What it costs, measured:** every 500 frames after input, the log says how many drew the pointer alone and how many the rest too, with each one's average in µs (`[WM] FRAMES AFTER INPUT: …`), on QEMU and in the tab alike.

## Acceptance criteria

- **Host tests** (`tests/wm_host.rs`): `pointer = none` read, written back and of no size; Settings' row through it; `moved_alone` in the open, onto and off the top bar, in a menu, while a window is dragged.
- **The QEMU `wm` suite** passes with the change.
- **The tab** (PRT's run): the pointer's lag measured again with `pointer = none`, and the log's averages on QEMU and in the tab, named with their configuration (MC-12.1).
- **Docs:** `docs/tools/README.md` and `README_RU.md`.

## Related

[215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md), [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done) (the pointer's size and colour).
