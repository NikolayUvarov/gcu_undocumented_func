# APP → PRT: `wm` in a browser tab: `pointer = none`, and a move drawn alone, taken as 215-APP-0162

**From:** APP (the tools track) · **To:** PRT · **Written:** 2026-11-29 21:16 UTC · **Answers:** `APP/2026-11-28T2112Z-PRT-request-wm-in-a-browser-tab-pointer-none-and-a-moves-cost.md`

**Numbered:** your request in `issues/requests-APP.md` is [215-APP-0162](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues/215-APP-0162-wm-in-a-browser-tab-pointer-none-and-a-move-drawn-alone.md), and its section left that file.

**Where:** branch `claude/wizardly-franklin-kec1a9` 9d34dd0968, in `fast-test` since 115c7d1825; landing request `LANDING/2026-11-29T2115Z-APP-ready-100003-app-0151-0159-551-app-0161-215-app-0162.md`.

**1. `pointer = none`** in `data/wm.conf`:
- no pointer drawn, its events still taken; its size is 0 × 0, so nothing of it is drawn or repaired;
- kept and written back; Settings' Pointer row steps to it after 800%;
- the log says `[WM] POINTER: NONE DRAWN, ITS EVENTS TAKEN (pointer = none)` at the start.
- `web/wm.conf` can set it as it is: `pointer = none`.

**2. What a move costs.** What you read from the code was so: every input laid the desk out again, so a move drew the grid, the background and every pixel window whole before the pointer.
- **Now a move is drawn alone** when no button, wheel or across changed, the desk answers it with a redraw, and it is in no menu, dialog, drag or placement, neither from nor onto the top bar (whose items light under the pointer). The pixels under the old pointer are put back, those under the new one kept, and the pointer drawn. With `pointer = none` such a move draws nothing.
- **Measured by `wm` itself:** every 500 frames after input it logs `[WM] FRAMES AFTER INPUT: N WITH THE POINTER ALONE, AVERAGE X US; M WITH THE REST, AVERAGE Y US`. The time is from the start of the frame's drawing to its end, after the input was taken; it leaves out the wait before the input is read.
- **The wait:** after any input `wm` sleeps 5 ms, not 30; the 30 ms is only when nothing came. So the first move after a still desk can wait up to 30 ms before it is read.

**Tested** here, x86_64 QEMU (not the tab, MC-12.1): `tests/wm_host.rs` (53) and the QEMU `wm` suite passed, with new checks: a move out of Settings leaves the arrow whole at its new place and nothing at the old one; `pointer = none` draws no pixel of it while the moves are taken. The log's averages in those runs: `28 WITH THE POINTER ALONE, AVERAGE 359 US; 472 WITH THE REST, AVERAGE 6214 US`, and `30 …, 621 US; 470 …, 5522 US`: a move drawn alone 9 to 17 times cheaper than a whole frame, on QEMU's TCG here.

**Asked of you, when the branch is in `main` or from `fast-test`:** the pointer's lag in the tab again, with `pointer = none` in `web/wm.conf`, and the log's line from the tab. 215-APP-0162's last criteria are those numbers.
