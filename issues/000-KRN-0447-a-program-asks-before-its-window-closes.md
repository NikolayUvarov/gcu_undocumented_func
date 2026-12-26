# 000-KRN-0447 — A program may ask before its window closes

**Type:** libmind, `window.wit` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** G / 257, 259 · **Constitution:** MC-2.10, MC-12.4

**Asked by:** APP, for [257](../issues-done/257-full-text-editor.done) and [259](../issues-done/259-spreadsheet.done)

## Problem

When the manager closes a window (Alt+W, `[x]`, Alt+X), `mind::windowed` ends the program at its next wait or event. `edit` and `calc` lose what was not saved, without a question.

## Plan

`window.wit` 2.2:

1. **`windowed::closes_itself()`**, once at the start: a close no longer ends the program.
2. **`windowed::closing()`** tells of a close once. The program asks its question in its own window, which stays on view.
3. **`windowed::stays()`**: the window is an open one again. A program that does not stay ends by itself.
4. **For the manager:** the state in the surface's header reads `asks` (3) from the moment the program took the close until it ends or stays. So a manager knows an answered window from one whose program does not react. The program writes the state over a close alone.
5. A program that does none of this ends at a close, as before.

## Acceptance criteria

- [x] A program that takes its closes stays after the first, with its window open and its waits whole, and ends at the second (`wintest ask`, the `wm` suite).
- [x] Nothing but a close can be answered (`tests/window_host.rs`).
- [x] `edit` and `calc` ask before they close with unsaved changes (APP's part): [000-APP-0323](../issues-done/000-APP-0323-programs-ask-before-their-window-closes.done).

## Progress, 2026-12-24

Made on `claude/000-KRN-0446-a-windows-size-before-its-title`; the host test passes, and the whole `wm` suite on x86-64 (QEMU 8.2.2, 4 CPUs, 25 checks): `wintest ask` in a window of its own stayed after Alt+W, with half a second of waits in 6 of 100 ms, and ended at the second.

**Not run on aarch64:** `wintest ask`, as the `wm` suite does not run there ([000-KRN-0446](../issues-done/000-KRN-0446-a-windows-size-before-its-title.done)).

**For APP:** `wm` still says "Closing …: its program is asked to end" when the program stays, and Alt+X ends `wm` after 3 s whatever a program asks. A program can write the state as every byte of its header, so `asks` must not keep the user from ending it.

**Landed in round 260** (`main` ba5a39fcfcda, 2026-12-25; gate `r260`). APP's part is left: `edit` and `calc`, and `wm`'s text when a program stays.

## Related

[000-KRN-0446](../issues-done/000-KRN-0446-a-windows-size-before-its-title.done).
