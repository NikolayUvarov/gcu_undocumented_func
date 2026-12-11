# 177-APP-0094 — `wm` over several monitors, and the `displays` tool

**Type:** tools (`wm`, `displays`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (the desk's layout over two screens written, 2026-11-22; the windows over it, 2026-11-25; the desk drawn and lent on 1.7, `screen place`, and the places on Settings' Screen page, 2026-12-10) · **Blocked by:** `KRN`: the pointer put back on a screen ([requests-KRN.md](requests-KRN.md), 2026-12-10); [177](177-display-output.md)'s steps 0–1 (every output and its EDID, every screen the firmware lit, in `BootInfo`), and the interface versions its later steps need · **Main task:** [177](177-display-output.md) · **Roadmap:** track G · **Constitution:** MC-12.4

**Recorded by:** the kernel track (KRN), 2026-10-12, in `requests-APP.md`, for main task 177, at the maintainer's request (several monitors, their positions, and the GPU for the picture). Numbered by the tools track on 2026-10-20, at the maintainer's word.

## Problem

`wm` draws on one screen. The maintainer asked for several monitors and their positions.

## Plan

177's step 2, `wm`'s side:

- each output's rectangle in `wm`'s desk;
- windows placed per output, and moved between them;
- a `displays` tool that lists the outputs, their modes and positions;
- `wm`'s Settings, Screen page, writing `data/displays.txt` (positions, the primary output).

## Acceptance criteria

With QEMU's two outputs (or two screens in `BootInfo`), `wm` shows a window on each, and `displays` lists both with their positions; a position set in Settings is read back after a restart.

## Progress (2026-11-27): any number of screens

- **Why:** the maintainer's word on the Ryzen, passed on by DRV (`KRN/2026-11-27T0613Z-DRV-three-screens-the-maintainers-word-both-hdmi-sockets-light-and-what-waits-for-you.md`): «они все должны работать, все три оба hdma и type-c».
- **Written** in `wm/src/screens.rs`:
  - `layout(first, others)`: each `Beside { size, side, of }` placed in turn on its side of an earlier screen, aligned at that one's top or left edge, and past any screen already on that side;
  - `beside`: of the screens wholly on that side that share rows (or columns) with this one, the nearest;
  - `Desk::arrange`: a window whose screen is gone goes to the first.
- **Tested** in this container, x86_64: `tests/wm_host.rs`'s `the_desk_over_three_screens` (DP-2's 3440x1440 between two 1366x768 HDMI monitors: a window from the left one to the middle and on to the right, the middle's edges crossed, the right one gone), with the 51 tests before it; the QEMU `wm` suite passes (17 checks) on its one screen.
- **For KRN's 1.5,** what `wm` needs of it is the same for three as for two: each screen's size and where it lies. The layout is planned as lines `screen N SIDE of M` in the shell's `data/displays.txt`, given to `wm` at its start; not written yet.

## Progress (2026-12-09): KRN's `display.wit` 1.7, and the desk from its `screens`

- **Agreed with KRN** (`KRN/2026-12-02T1245Z-APP-re-177-krn-0274-…`, `APP/2026-12-03T1233Z-KRN-re-one-desk-…` and `…1458Z-KRN-display-wit-1-7-is-on-its-branch-…` on `internal-dev-messages`):
  - one desk;
  - `screens` gives each screen's name, size and place in pixels, and a `generation`;
  - `wm` lends the desk's memory (`desk-surface`) and calls `desk-drawn` with each frame's changed rectangle;
  - `place NAME right-of|left-of|below|above OTHER [start|end]` sets a screen's place, kept by the shell in `data/displays.txt`.
- **Written, with no system calls:** `screens::from_pixels`. It makes `wm`'s `Layout` of cells from the desk's pixel size and its screens' places, the first screen first. A cell across two screens' edge is on neither.
- **Tested:** `tests/wm_host.rs`'s `the_desk_from_display_wit_1_7s_screens_in_pixels`, the Ryzen's three monitors at 200% and two screens at 150%, with the 54 tests before it.
- **Waits for:** 1.7 in `main`. KRN's branch `claude/177-KRN-0274-one-desk` is in `fast-test`, not in the landing queue; asked on 2026-12-09. Then:
  - `wm` draws into the desk and calls `desk-drawn`;
  - the pointer's area is the desk;
  - the shell's `screen place …` and the Settings page.
- **The maintainer's run on the Ryzen, 2026-12-02:** three monitors, each showing the first screen; the desk spread over them is this task's and 0274's.

## Progress (2026-12-10): the desk drawn and lent, `screen place`

- **Written** (after 1.7 reached `main`):
  - `wm` asks the compositor for the screens. With more than one, or with `desk = always` in `data/wm.conf` on one, it takes a memory the size of the desk and lends it with `desk-surface`. It draws every screen there: the background over the whole desk; its information, the bars, the settings and the run line on the first screen; the windows wherever the layout puts them (2db5b0c7c).
  - Each frame records the pixels it changed, one box per screen (`wm/src/damage.rs`), and sends them with `desk-drawn`.
  - A new generation of the screens (polled every 2 s), a stale answer, or a changed scale or `desk` key lays the desk out again. A refused desk leaves `wm` on the first screen until the screens change, and the log says why.
  - The state line after a new scale or desk shows the frames' new places (96d4af095): the scale is applied at the next turn of `wm`'s loop.
  - The shell's `screen` lists the desk's screens; `screen place NAME right-of|left-of|below|above OTHER [start|end]` sets where one stands and keeps it in `data/displays.txt` (3710edd8c).
- **Tested** at 96d4af095, x86_64, on i9 through Effector: the QEMU `wm` and `shell` suites, 35 checks, all passed. Among them:
  - the desk lent with `desk = always` on QEMU's one screen (1280x800, generation 1), the pattern moving through `desk-drawn`, let go at Alt+Q; `desk = auto` with one screen lends nothing;
  - `screen`: the desk listed; a place for HDMI-A-1 given, kept and set again by a restarted shell; a malformed name and a screen against itself refused.
- **Not yet:**
  - two screens in QEMU;
  - the Settings page for the screens' places (done below);
  - the pointer across screens;
  - a run on the Ryzen's three monitors;
  - the aarch64 suites.

## Progress (2026-12-10, later): the places on Settings' Screen page

- **Written:**
  - Settings' Screen page has a row for each screen after the first, `Screen 2` to `Screen 8`. It shows the screen's name and where it stands, read from the desk's rectangles, the screen before it tried first (`HDMI-A-1 < right-of DP-2 at its top >`; `settings::place_of`).
  - ← → step the place through each earlier screen, each side and each edge, round, and a click steps it on. The page shows the place asked for until the screens are read again.
  - Each step sends the shell's `screen place NAME SIDE OTHER start|end`. The shell gives it to the compositor and keeps it in `data/displays.txt`, and `wm` reads the screens again at once. The shell takes `screen` from a program at once, as it takes `volume` and `mic`: it changes no authority (`shell/src/clients.rs`).
  - Without the shell's commands the page says so and asks nothing. On one screen there are no place rows.
- **Tested** in this container: `tests/wm_host.rs`'s `the_screen_page_places_each_screen_through_the_shell`, 61 tests in all, covers:
  - the Ryzen's three monitors read back;
  - each side and edge read from rectangles, and screens apart;
  - the steps both ways and round;
  - the rows drawn;
  - no shell, and one screen;
  - the status naming the row.

  `tests/shell_host.rs` (45) checks that `screen` and `screen place` are taken at once, and asked with `>`. `wm` and `shell` build for x86_64 and aarch64 with no warnings.
- **QEMU x86-64** at `bc04565f7` (i9 through Effector, QEMU 8.2.2, 4 CPUs): the `wm` and `shell` suites passed, 29 checks, the Screen page's scale and pointer among them. QEMU has one screen, so the place rows are not shown there.
- **QEMU x86-64 again** at `c266d7d48`, after the Screen page took its `Mode` row (000-APP-0111) before the place rows: the `wm` and `shell` suites passed, 37 checks.

## Progress (2026-12-10, late): the pointer put back on a screen

- **KRN's call** is 177-KRN-0347, `mind::input::pointer_to(x, y)`, waiting for the round after 221.
- **Written, with no system calls:** `screens::put_back`. For a pointer where no screen shows it, it gives the nearest pixel of the nearest screen; it gives none when a screen shows it, or none has pixels.
- **Tested:** `tests/wm_host.rs`'s `the_pointer_put_back_on_a_screen`, on the Ryzen's three monitors with their tops aligned: below the middle one straight up, past its corner to its corner, and below the right one to whichever pixel is nearest. 63 tests in all.
- **`wm` uses it** (2026-12-11, after round 222 landed 177-KRN-0347; criterion 3 of that issue):
  - on a lent desk of several screens, each pointer event whose pixel no screen shows is put back on `put_back`'s pixel with `pointer_to`;
  - the event then carries that pixel's cell, so a click or a drag there acts where the pointer is drawn.
  - `wm` builds for x86_64 and aarch64 with no warnings, and the host tests pass (63).
  - QEMU has one screen, where the call is never made; a machine with screens of different sizes (the Ryzen's) is its check.
  - The QEMU `wm` suite passed on x86-64 at `767703cf5` (i9 through Effector, QEMU 8.2.2, 4 CPUs), 18 checks, the desk lent and the pointer's among them.
- **The pointer across screens** waits for `KRN`: on screens of different sizes it can go where no screen shows, and `wm` cannot put it back without a call in `libmind`'s input (`requests-KRN.md`, 2026-12-10).
- **Not yet:**
  - two screens in QEMU, which would show the rows on a machine;
  - the pointer (above);
  - a run on the Ryzen's three monitors.

## Related

[177](177-display-output.md) (display output).

## Progress (2026-11-22)

- **The Ryzen's second monitor.** DRV asked for `wm` on two screens, an extended desktop, from the maintainer's ask after he saw 213-KRN-0272's mirror (`APP/2026-11-22T0829Z-DRV-request-wm-on-two-screens-an-extended-desktop-with-the-second-placed-relative-to-the-first.md`). Taken as this task.
- **KRN's plan,** [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md): `display.wit` 1.5, `extend` and a side, and a surface the task in front lends.
- **APP's answer** (`KRN/2026-11-22T1240Z-APP-re-the-second-screens-fit-213-APP-0158-and-177-KRN-0274s-plan.md`):
  - one surface for the whole desktop, which the compositor cuts into the two screens, so `wm`'s grid, pointer and windows stay one space;
  - the pointer's crossing is `wm`'s, through `mind::input::pointer_area_cells` set to the whole desk;
  - `wm` reads the layout from `mirror`.
- **Written, with no system calls:** `wm/src/screens.rs`, tested in `tests/wm_host.rs` (`the_desk_over_two_screens`):
  - the desk for the first screen and the second on a side, aligned at the first's top or left edge;
  - which screen a cell is on, the corner neither covers going to the nearest;
  - the screen beside another;
  - a window moved to another screen at the same place in proportion, its size kept where it fits.

## Progress (2026-11-25): the windows over two screens

- **Written, with no system calls,** in `wm/src/desk.rs` and `wm/src/screens.rs`:
  - `Desk` lies over a `Layout`, one screen until the compositor offers a second. `arrange` lays the windows out on a new layout, each keeping its screen, its place and its share of it; `rescale` is `arrange` with one screen.
  - The bars are the first screen's. A window goes on the area of the screen under its middle: the first below the top bar and above the status line, another screen whole.
  - A window across the edge stays across it while every cell of it is on a screen's area; one over the top bar or in the corner neither screen covers is moved inside its screen.
  - Maximize, halves and quarters are within the window's screen. A window snaps to the outer edges of its screen; an edge with another screen beyond is crossed, not stuck to.
  - **Alt+Shift+arrows** move the window to the screen on that side, at the same place in proportion, its size kept as far as that screen holds it. One that fills a half, a quarter or the whole area fills the same share there. The frame `[⇕]` gives back goes with it. With no screen there the status line says `To another screen: no screen is to the right of this one`.
  - A full-screen window covers its own screen. The other keeps the desk, its windows and the mouse.
- **Tested** in this container, x86_64, 4 CPUs: `tests/wm_host.rs`'s `the_windows_on_two_screens`, and the 50 tests before it unchanged, so one screen behaves as it did; the QEMU `wm` suite passes (17 checks) on its one screen. Two screens are tested on the host alone (MC-12.1).
- **Left:**
  - 1.5 in `main` (177-KRN-0274's plan: a surface per extra screen, `extend-surface`; APP asked for one surface for the whole desk, not answered yet);
  - the bars, the dialogs, the menu and Settings drawn on the first screen, and the pixels, the background and the pointer over both; the run window and the list on the pointer's screen;
  - the pointer's area over the whole desk;
  - the layout read from `mirror`, and the shell's `screen second extend <side>`;
  - the Ryzen's run.

