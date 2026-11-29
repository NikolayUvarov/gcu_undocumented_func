# 215-APP-0162 — `wm` in a browser tab: `pointer = none`, and a move of the pointer drawn alone

**Type:** tools (`wm`) · **Owner:** tools track (`APP`) · **Priority:** P2 (the maintainer's word that the pointer lags badly in the tab) · **Status:** in progress (done in QEMU on x86; the tab's measure left, PRT's) · **Blocked by:** — · **Main task:** [215](215-mind-core-in-a-browser-tab.md), for [215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-12.1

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

## Progress (2026-11-29)

- **Written** as planned: `wm/src/pointer.rs` (`NONE`), `background.rs` (read and written), `settings.rs` (the row's cycle), `desk.rs` (`Wm::moved_alone`), `main.rs` (the move drawn alone: `save_under`, `put_under`; the frames' times, `Moves`).
- **Found on the way:** the cells under the last pointer were counted from its far corner, `x + w - 1`, which wraps for a 0 × 0 pointer at the screen's row or column 0. A pointer of no size has no cell under it now.
- **Tested** in this container, QEMU x86_64, TCG, 4 CPUs, 1280 × 800 (not the tab, MC-12.1):
  - `tests/wm_host.rs`, 53 tests;
  - **the QEMU `wm` suite**, twice: once as it was (all 17 checks passed with the move drawn alone), then with its new checks. Out of Settings the 200 % yellow arrow, moved off the top bar, showed its 108 yellow pixels at the new place and none at the old one. `pointer = none` past 800 %: the log's line, Settings' row, no yellow pixel before or after the mouse moved, and the state line's pointer moved all the same.
  - **The log's averages** in those runs: `FRAMES AFTER INPUT: 28 WITH THE POINTER ALONE, AVERAGE 359 US; 472 WITH THE REST, AVERAGE 6214 US`, and in the second `30 …, AVERAGE 621 US; 470 …, AVERAGE 5522 US`. Later lines of 500 frames had no move drawn alone (keys and menus), 4086 to 4394 µs.
  - Each move drawn alone was 9 to 17 times cheaper than a whole frame there. That is QEMU's TCG on this host, not the browser's emulator.
- **Left:** PRT's measure in the tab with `pointer = none` in `web/wm.conf`, and the log's line from there.

## Related

[215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md), [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done) (the pointer's size and colour).
