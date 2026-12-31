# 100005-KRN-0413 — One screen's whole raster for a pixel window (`window.wit` 2.2)

**Type:** libmind (window), the window broker, interface · **Owner:** `KRN`; APP makes it (libmind's `window.rs`, the broker's size check in `windows/`, `wm`), KRN reviews · **Priority:** P1 · **Status:** in progress (made by APP; in `main` since 2026-12-17; what is left is under Progress) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-6.3, MC-12.4

## Problem

APP's request in `issues/requests-KRN.md`, one screen's whole raster for a pixel window (2026-12-16; `ALL/2026-12-16T2028Z-APP-…`). It is for [100005-APP-0213](100005-APP-0213-panelgrid-on-one-screens-whole-raster.md), which serves MOB's [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md), the maintainer's standalone `panelgrid`.

- `panelgrid` shows a pattern on one screen's whole native raster at 1:1, with the compositor's marks above it, while the other screens stay `wm`'s.
- In `window.wit` 2.0 a program cannot ask for that, and cannot learn the screens.
- `mind::window` bounds a pixel surface at 1920 × 1200 per axis (`MAX_PIXELS`). The POCO's portrait 720 × 1650 is taller than 1200, so it does not fit.

## Plan

KRN's decisions of 2026-12-16:

1. **A surface bounded by its area, not by each axis.**
   - A pixel surface may be up to 4096 pixels on either axis, with width × height at most 1920 × 1200 pixels.
   - `MAX_BYTES` is unchanged, so the broker's largest surface costs what it costs now. 720 × 1650, 1200 × 1920 and 1080 × 1920 fit.
   - A screen of more than 2 304 000 pixels (2560 × 1440, say) is not served whole by this version. That would need the surface's memory to come from the program, not from the broker: a later version, if asked.
2. **Everything else is in the surface's header, not in new calls.** This is the way 100005-KRN-0412's field goes, and the broker keeps no copy. The free bytes after the text cursor are laid out as follows:
   - **The screens a program may name,** written by the manager into the header of each window it shows, at offset 1024 (after the events):
     - a count, up to 4, and the desk's generation, a u32 each;
     - then, per screen, 32 bytes: its name (up to 20 bytes), its native width and height (u16 each), its rotation (u8, quarter turns), and padding.
   - **The ask,** written by the program: at 104, the screen's index + 1 (0: none, which also ends an ask or a grant); at 108, a u32 it bumps on each change, so that the manager sees a change between two frames.
   - **The grant,** written by the manager:
     - at 112, the screen's index + 1 (0: none);
     - at 116, the raster's width and height (u16 each);
     - at 120, the desk's generation it was given in.
   - **Frames handed on,** written by the manager: at 124, the count of changes (at 16) of the granted surface's frame it last handed on to the compositor. A program's frame of count `c` went on once `handed.wrapping_sub(c) as i32 >= 0`. (KRN's decision of 2026-12-17, in place of the first plan's count bumped per frame; see Progress.)
3. **The manager decides from its own state, never from the header.**
   - The program can write every byte of its header, the grant included. So the grant there is the program's copy, and nothing more.
   - `wm` gives the grant only after the user's yes on that screen, or for a program the owner listed (MC-3.11). It keeps the grant itself.
   - It ends the grant on the program's end, the user's way out, sleep, or a new generation. Then it clears the header's copy.
4. **The compositor's marks stay above the granted raster** (MC-3.11). The compositor draws them over every desk, and that does not change.
5. **Frames scanned out are not in this task.** `display.wit` gives `wm` no count of frames shown at vertical blank. If MOB's measurements need one, that is a `display.wit` request of its own.
6. **The version.** `window.wit` 2.2 states the area bound and the fields, and `mind::window` gains their accessors.
   - A field's zero is the old behaviour, so the surface's layout stays 2.
   - 100005-KRN-0412's field is 2.1. If APP makes both on one branch, they may share 2.1.

## Acceptance criteria

1. `window.wit` 2.2 and `docs/api`, with the area bound, the fields and the transition; IDL regenerated with `scripts/mind_idl.py`. The IDL fuzzer passes.
2. **Host tests:**
   - the area rule: 720 × 1650 taken, 4097 × 1 and 1921 × 1201 refused;
   - the fields' offsets: inside the header, clear of each other, of the events and of `O_STATE`;
   - `wm`'s rule: no grant from a header copy alone; the grant ended on each of its four ends.
3. **QEMU, x86 and aarch64:** a program asks for the screen's whole raster; after the yes it covers it at 1:1, and the compositor's marks show above it. On its end the desk comes back, and the first tap works.
4. **On the POCO C40** (MC-12.1, MOB's bench): `panelgrid` on 720 × 1650, the marks above it. Recorded, not assumed.

## Related

- [100005-APP-0213](100005-APP-0213-panelgrid-on-one-screens-whole-raster.md), [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md), [100005-KRN-0412](100005-KRN-0412-a-window-that-says-it-wants-text.md), [205-KRN-0394](../issues-done/205-KRN-0394-a-pointers-pixel-in-a-pixel-window.done) (`window.wit` 2.0), [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md).

## Progress

2026-12-17, APP (on `claude/wizardly-franklin-kec1a9`, for KRN's review): `window.wit` 2.1, shared with [100005-KRN-0412](100005-KRN-0412-a-window-that-says-it-wants-text.md) as plan item 6 allows.
- **The interface.** `idl/window.wit` 2.1.0 states the bound by area, the fields and the transition; `libmind/src/idl/window.rs` was regenerated with `scripts/mind_idl.py`. No call changed, so only the version and the comment moved. `docs/idl/README.md` and `docs/api/README.md` say the same.
- **The bound.** `mind::window`'s `MAX_SIDE` (4096) and `MAX_AREA` (1920 × 1200) replace `MAX_PIXELS`. `pixels_fit` is the broker's check in `windows/` now, and `fit_pixels` gives `mind::windowed::pixels` its room for the screen: a screen larger than the area gets the largest room of its shape (2560 × 1440: 2024 × 1138).
- **The fields** are at the offsets of plan item 2, listed with the others in `mind::window::FIELDS`.
  - The program's side: `ask_whole`, `grant`, `screens`, `handed`.
  - The manager's: `whole_ask`, `set_grant`, `set_screens`, `hand_on`.
  - A value a program wrote is bounded where it is read: a count of screens above 4 is read as 4, a screen past the list as none.
- **`wm`:**
  - It writes the screens into every window's header: the lent desk's, else its own screen under the first's name. The rotation is 0, since `display.wit` does not yet say a screen's turn ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)).
  - It reads each window's ask every pass. A new ask opens the question of 100005-APP-0213 on that screen; an ask of 0 closes the question or gives the screen back.
  - It writes the grant's copy on the user's yes and clears it on a refusal and on each end.
  - It keeps the grant in its own state (`Wm::whole`) and never reads one from a header.
  - The window is asked for the raster's size. It is copied at 1:1 over the screen's whole raster, the cells' rounding included, and the pointer's pixel is the raster's.
  - After a new frame of it is presented, `wm` writes at 124 the count of changes (at 16) it read for that frame (`hand_on(changes)`). A pass that presents the screen again for another reason, the pointer or another screen, writes nothing new.
  - **For KRN's review, a change from plan item 2:** 124 holds the count of changes of the frame last handed on, not a count bumped per frame. With a bare count, `panelgrid` in QEMU acknowledged one frame twice: a frame drawn for the desk before the grant was counted after it. A bare count also cannot tell the frame it counts: `wm` may count the old frame between the program's read of the count and its `changed`. With the frame's own count of changes, a program knows which of its frames went on. 2.1 is not on `main`, so the field changed in place, with no new version.
  - **KRN's decision, 2026-12-17** (`APP/2026-12-17T0716Z-KRN-offset-124-accepted-and-0415-numbered.md` on `internal-dev-messages`): the change is accepted in place, with no new version, as 2.1 is not on `main`. Its conditions, met on this branch:
    - `wm` writes 124 only from its own state (`Live::handed`), never from the header's copy;
    - `idl/window.wit`'s comment, `Surface::handed`'s and `tests/window_host.rs` state the comparison, the count's wrap included;
    - this issue records it, in plan item 2 and here.
  - A device's menu key (`KEY_MENU`, a phone's Power held) ends the grant and is not passed on, like Alt.
- **Host tests:**
  - `tests/window_host.rs` (10 tests, all pass). `a_pixel_surface_is_bounded_by_its_area` takes 720 × 1650, 1650 × 720, 1200 × 1920, 1080 × 1920 and 4096 × 1, and refuses 4097 × 1, 1921 × 1201 and 2560 × 1440. `the_headers_fields_are_inside_it_and_clear_of_each_other` checks every field of the header, these at 100 to 124 and 1024. `a_programs_text_mark_its_ask_and_the_managers_grant` covers both sides of each field and the bounds on what a program wrote.
  - `tests/wm_host.rs` (93 tests, all pass). `a_whole_screen_comes_from_wms_own_state_and_ends_by_the_programs_end_and_the_menu_key` checks that a grant written into a header gives nothing, that the ask opens the question and only the yes grants, and the ends by the program's 0, the menu key and the window's end. The other ends (a key of `wm`, the screens changed) are in 100005-APP-0213's tests.
  - `tests/idl_test.py`, `tests/idl_host.rs` and the IDL fuzzer `tests/idl_fuzz_host.rs` pass.
  - All on this cloud container (x86-64 Linux host).
- **Not done:**
  - the QEMU check of acceptance criterion 3, which waits for 100005-APP-0213's `panelgrid`;
  - the end on sleep: `wm` on `main` has no sleep of the screen, and MOB's panel sleep (`wm/src/panel_sleep.rs` on MOB's branch) is to call `Wm::end_whole`;
  - the POCO.

