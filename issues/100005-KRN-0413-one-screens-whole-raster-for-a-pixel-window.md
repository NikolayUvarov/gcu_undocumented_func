# 100005-KRN-0413 — One screen's whole raster for a pixel window (`window.wit` 2.2)

**Type:** libmind (window), the window broker, interface · **Owner:** `KRN`; APP makes it (libmind's `window.rs`, the broker's size check in `windows/`, `wm`), KRN reviews · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-6.3, MC-12.4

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
   - **Frames handed on,** written by the manager: at 124, a u32 bumped each time it hands a new frame of the granted surface to the compositor.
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

- [100005-APP-0213](100005-APP-0213-panelgrid-on-one-screens-whole-raster.md), [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md), [100005-KRN-0412](100005-KRN-0412-a-window-that-says-it-wants-text.md), [205-KRN-0394](205-KRN-0394-a-pointers-pixel-in-a-pixel-window.md) (`window.wit` 2.0), [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md).
