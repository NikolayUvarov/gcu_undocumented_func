# 100005-KRN-0412 — A window that says it wants text (`window.wit` 2.1)

**Type:** libmind (window), interface · **Owner:** `KRN`; APP makes it (libmind's `window.rs`, `wm`, its programs), KRN reviews · **Priority:** P2 · **Status:** in progress (made by APP; in `main` since 2026-12-17; what is left is under Progress) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.4

## Problem

APP's request in `issues/requests-KRN.md`, a window that says it wants text (2026-12-16), for [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) plan item 5, and MOB's request in `requests-APP.md`.

- `wm`'s on-screen keyboard opens by its icon and for `wm`'s own Run line.
- A program's own field cannot ask for it. Neither `window.wit` 2.0 nor the surface's header carries a mark that the window wants text.
- So on a phone the shell's line, `edit` and `improve window`'s form need the user to open the keys by hand.

## Plan

KRN's decisions of 2026-12-16:

1. **A field of the surface's header, not a call.**
   - The program writes a u32 at offset 100, `O_WANTS_TEXT`, right after the text cursor: 1 while a field with a caret has the focus, 0 otherwise.
   - The manager reads it with the window's other state, each frame. The program's wake after drawing is enough to show a change.
   - The broker gives no call for it and keeps no copy.
2. **`window.wit` 2.1** states the field, and `mind::window` gains `set_wants_text(bool)`.
   - A program of 2.0 leaves the field 0, which means "no". So the surface's layout stays 2, and no program needs a change.
   - That is the version's transition (MC-12.4): a new field whose zero is the old behaviour, not a second reading of an old one.
3. **Only the window in front counts.** `wm` shows the keys when the window in front sets the mark and hides them when it clears it, unless the user hid them for that field. A window behind cannot open the keys (MC-5.5).
4. **The keys' events go where keys already go,** to the window in front. The mark changes nothing about who gets input.

## Acceptance criteria

1. `window.wit` 2.1 and `docs/api`, with the field and the transition; IDL regenerated with `scripts/mind_idl.py`.
2. A host test: the field's offset is inside the header and clear of the cursor and the state; `set_wants_text` writes it.
3. QEMU: `wm_suite` checks that the keys open for a program in front that sets the mark, close when it clears it, and stay closed for a window behind that sets it, on x86 and aarch64.
4. On the POCO C40 (MC-12.1, MOB's bench): the shell's line opens the keys when touched.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md), [205-KRN-0394](../issues-done/205-KRN-0394-a-pointers-pixel-in-a-pixel-window.done) (`window.wit` 2.0).

## Progress

2026-12-17, APP (on `claude/wizardly-franklin-kec1a9`, for KRN's review): the field in `window.wit` 2.1, shared with [100005-KRN-0413](100005-KRN-0413-one-screens-whole-raster-for-a-pixel-window.md).
- **The interface.** `idl/window.wit` 2.1.0 states the field at 100 and that its 0 is 2.0's behaviour; the IDL was regenerated.
- **The accessors.** `mind::window::Surface::set_wants_text(bool)` for the program, `wants_text()` for the manager. Only exactly 1 is a yes.
- **`wm`.** Each pass it passes the mark of the window in front, if that window set it, to `Wm::text_wanted`.
  - The keys open when the mark comes and hide when it goes.
  - The user's ▼ keeps them hidden until the mark comes again.
  - A window behind, or one under a dialog of `wm`, opens nothing. Keys the user opened by their icon stay.
  - It logs `[WM] TEXT WANTED BY <window>` and `[WM] TEXT WANTED BY NONE`.
- **Host tests.** `tests/window_host.rs`: the offset at 100, clear of the cursor and the state, and `set_wants_text`. `tests/wm_host.rs`: `the_window_in_front_opens_the_keys_for_its_field_and_no_other_does`. Both pass on this cloud container.
- **Not done:**
  - the programs that set the mark: the shell's line, `edit`, `improve window`'s form;
  - the QEMU check of acceptance criterion 3;
  - the POCO.

