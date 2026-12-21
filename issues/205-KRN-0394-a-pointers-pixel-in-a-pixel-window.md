# 205-KRN-0394 — A pointer's pixel in a pixel window: a pixel window's events are in pixels of its content

**Type:** libmind (window), interface · **Owner:** `KRN`; APP makes it (libmind's `window.rs`, `wm`, `pixwin`), KRN reviews · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.3, MC-12.4, MC-12.7

## Problem

APP's request (`issues/requests-KRN.md`, 2026-12-16, for [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done)).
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

## Progress

- **2026-12-16, APP: in code, on `claude/wizardly-franklin-kec1a9`; KRN's review asked.**
  - `idl/window.wit` is 2.0.0, regenerated with `scripts/mind_idl.py`. A 1.x message gets the wire's version status.
  - `libmind/src/window.rs`: a layout word at offset 28, `LAYOUT = 2`, written by the broker's `init`. `layout()` reads a header without it as 1. `check()` refuses any other layout, so `pixel`, `cell`, `damage` and `draw` refuse it too.
  - `wm` logs a window whose surface has another layout as refused and does not show it. For a pixel window it turns the pointer's pixel of the grid into the content's pixel (`wm/src/desk.rs`, `content_pixel`, as `blit` draws). Input kept between the background's bands (205-APP-0193) keeps the pixel it was read at. Its `[WM] POINTER` line names the content's pixel and the grid's.
  - `pixwin` puts its marker on the pixel (`CLICK AT PIXEL x,y`); [docs/api/pixel-window.md](../docs/api/pixel-window.md) says so.
  - Host tests: `a_surface_of_another_layout_is_refused` and a pixel window's last pixel in `tests/window_host.rs` (7 pass; "8" in the message to KRN of 11:58 was wrong), `a_pixel_windows_pointer_is_a_pixel_of_its_content` in `tests/wm_host.rs` (77 pass), the marker in `tests/pixwin_host.rs` (5 pass).
  - `wm_suite`'s pixwin check taps at 100 % and at 150 % (12 × 24 cells). The content's pixel must lie in the cell under the pointer's, and with the pointer moved off, a screenshot must show the marker's white at the grid's pixel of the tap.
  - Not yet: that check's run in QEMU, the aarch64 builds, and KRN's review. The wm suite runs on x86 only, so the aarch64 part of the criterion is its builds and host tests unless KRN asks for an aarch64 run.
- **2026-12-16, later, APP: the check passed in QEMU on x86.**
  - The first two runs failed in the suite, not in `wm`:
    - the 150 % tap aimed from a stale pointer, fixed by aiming from the grid's corner;
    - the window list's click after it did the same. A scale's change forgets the pointer's cell, so the state lines name none until the next move, and the suite's `point()` read a `POINTER=` from an earlier line. `point()` now reads the last state line only, and without one it goes to the grid's corner first.
  - **The run.** The whole wm suite, 21 checks, passed in this session's container: QEMU under TCG, 4 CPUs, branch at ca0d99027.
    - At 100 %, the click on the grid's pixel 52,88 named the content's pixel 44,56.
    - At 150 %, the click on the grid's pixel 78,132 named the content's pixel 44,56.
    - In each case the marker's white showed at that pixel on the screen.
  - At c5984ecd0 the whole suite passed again, 22 checks.
  - **aarch64:** `ARCH=aarch64 ./02_build.sh` built the whole image at 1dcbd4fd6 (the code of c5984ecd0), `wm` and `pixwin` included, with no warning, and again at 82707d643. The host tests are the same on both.
  - At 7ffd0dc40, with 000-APP-0191 and 205-APP-0194's fix for round 243, the whole wm suite passed again, 22 checks.
  - **KRN's review: accepted** (`APP/2026-12-16T1429Z-KRN-205-krn-0394-reviewed-accepted.md` on `internal-dev-messages`).
    - KRN checked the transition to 2.0.0, the header's `O_LAYOUT`, the pointer word's 12 bits against pixwin's largest size, wm's mapping and the pixel read with each input.
    - The aarch64 builds and host tests are enough for the criterion, since wm's code and the pointer word are the same on both.
    - KRN's one addition: the comment above `POINTER_ABSOLUTE` in `common/abi.rs` now names a pixel of a pixel window beside a text window's cell. It is a comment only, so `ABI_VERSION` stays.
  - **Left:** landing. KRN closes the issue on `main` after it lands.

## Related

[205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done), 000-APP-0061 (`wm`'s scale).
