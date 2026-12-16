# 100005-APP-0213 — panelgrid on one screen's whole raster, started from the console and the launcher, and the desk given back

**Type:** tools (`wm/`, a new program) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** KRN's answer to "One screen's whole raster for a pixel window" in [requests-KRN.md](requests-KRN.md) for the program's ask; `wm`'s side does not wait · **Asked by:** the mobile track (`MOB`) for the maintainer, 2026-12-16 ([requests-APP.md](requests-APP.md), "Standalone panelgrid and display handoff"; `ALL/2026-12-16T2009Z-MOB-panelgrid-standalone-bench-program.md` on `internal-dev-messages`) · **Roadmap:** H / 100005, G · **Constitution:** MC-3.11, MC-6.3, MC-12.1, MC-12.3, MC-12.4

## Problem

[100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md) asks for a separate test program. It shows a known pattern on one physical screen and changes it on command while a camera looks at the panel. MOB draws the patterns and measures them. APP's part:
- the program is started from the console and from the launcher;
- it covers one screen's whole native raster, and the compositor's own marks stay above it;
- the other screens stay usable;
- the desk comes back when the program exits or crashes, the screen sleeps or the desk changes, and the first tap after works.

What stands in the way today (read in the tree on 2026-12-16):
- **No ask for a whole screen.** In `window.wit` 2.0 a program creates a window of text or pixels, and the manager puts it in a frame on the desk's cell grid. A program cannot ask for one screen's whole raster. It cannot learn the screens either (name, native size, rotation, the desk's generation): that is `display.wit`'s, which only the manager holds.
- **The pixel bound.** `mind::window` bounds a pixel surface at 1920 × 1200 per axis (`MAX_PIXELS`). The POCO's portrait raster, 720 × 1650, does not fit.
- **The bench prototype runs inside wm.** 100005-MOB-0077 runs the pattern in wm's own loop, in a build of wm made for it (`MIND_POCO_PANEL_GRID`). wm answers nothing else meanwhile. The press on Run that started it lost its release, which 100005-APP-0209's `Wm::let_go` now forgets.
- **No proof of display.** A program learns no frame count from the manager. wm knows only that its `desk-drawn` call returned, not that the compositor scanned the frame out.

## Plan

1. **The ask, from KRN** (requested in [requests-KRN.md](requests-KRN.md), "One screen's whole raster for a pixel window"), in a new version of `window.wit` and of the surface's layout in `mind::window`, as KRN prefers:
   - a program's ask for one screen's whole raster for its pixel window, naming the screen, and its end;
   - the screens a program may name (name, native width × height, rotation, the desk's generation);
   - the grant shown in the window's header (the screen, its raster, the generation) and cleared when the manager ends it;
   - a pixel surface as large as the largest screen, 720 × 1650 at least;
   - a count of frames the manager handed on, and, if the compositor can give it, of frames scanned out.
2. **wm's whole-screen presentation:**
   - **The grant.** It is given only after the user says yes on that screen, in a question wm draws that names the program and the screen, or for a program the owner listed in `data/wm.conf`. A program's ask alone never gets it (MC-3.11).
   - **The picture.** The window covers the screen's whole raster at 1:1 from its corner: no frame, status line, keys or safe inset. The compositor's marks stay above it (KRN's, [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md)).
   - **The other screens.** The desk on the other screens stays wm's and answers the pointer and the keys.
   - **Input.** The pointer on the granted screen goes to the window as pixels. The keys go to it while it is in front, except a way out it never receives: a key, and on a phone a choice MOB's Power-key menu can call.
   - **The end.** The grant ends when:
     - the program ends or crashes (the broker removes its window);
     - it asks to end it, or the user takes the way out;
     - the screen sleeps;
     - the desk's generation changes (a turn, a screen added or gone).

     The desk, the keys and the pointer then come back (MC-6.3). wm's loop sees every event meanwhile, so the first tap after the end is a tap.
3. **The program `panelgrid`** (APP's frame around MOB's pictures):
   - **Start.** From the console (`panelgrid list`, `panelgrid start <screen>`) and from the launcher (Tools).
   - **Commands.** Its console takes a bounded command line: `list`, `start`, `show frames|grid|checks` with their numbers, `phase`, `hold`, `next`, `prev`, `play`, `status`, `stop`, after 100005-MOB-0078's list.
     - A line holds at most 128 bytes.
     - Numbers are checked against their ranges.
     - A command names its session, and a stale session or an unknown screen is refused with the reason.
     - A script over the cable is the same lines through the shell. Effector's control is EFF's (`requests-EFF.md`, "Panelgrid bench controls").
   - **Pictures.** It draws with MOB's generator (`tools/panel_grid.rs` on MOB's branch, used as a module, MOB's code) into the window's pixels, never stretched.
   - **Acknowledgements.** Each one names the frame, the session, the generation, the raster, the rotation, the pattern and the monotonic time.
     - It says `SUBMITTED` once the manager took the frame.
     - It says `SHOWN` only from the compositor's count, when there is one.
4. **Docs:** `docs/tools` gets the program and the grant. MOB's guide gets the move from wm's 0077 loop to the program, and the build switch goes when MOB says the program replaces it.

## Acceptance criteria

- [ ] KRN numbered the ask, or answered with another way that gives the same.
- [ ] wm, host tests:
  - the grant is refused without the user's yes;
  - the whole raster is shown at 1:1 at 720 × 1650, 1650 × 720, 1280 × 800 and an odd 1279 × 799, at 100, 150 and 200 %;
  - with two screens, the other one keeps answering;
  - each end gives back the desk, the keys and the first tap: exit, crash, the way out, sleep and a new generation.
- [ ] panelgrid, host tests: its command line, covering ranges, a stale session, a repeated command, an unknown screen and too long a line.
- [ ] QEMU x86-64: panelgrid is started from the shell and from the launcher on the 1280 × 800 desk, and its frame is acknowledged. `stop` gives back the desk, and the next tap works.
- [ ] On the POCO and a second panel: MOB's and the maintainer's, by 100005-MOB-0078's criteria.
- [ ] `docs/tools` describes the program and the grant.

## Related

- [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md): the patterns, the measurements and the plan this serves.
- [100005-MOB-0077](100005-MOB-0077-panel-grid.md): the bench prototype inside wm.
- [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md): the compositor's marks.
- [100005-APP-0209](100005-APP-0209-the-run-dialog-closed-by-a-finger.md): `Wm::let_go`, for the prototype's lost release.
- [205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md): pixwin, the pixel window example.
- [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md): the safe rectangle, which a whole-screen grant leaves out.

## Progress

2026-12-16: wm's side of plan item 2, in `wm/src/desk.rs`.
- **The grant.** `Wm::ask_whole(window, screen)` opens a question on the screen asked for (`Mode::Grant`, "Whole screen"), with `[ Allow ]` and `[ Refuse ]`; Refuse is chosen first. The ask fails at once, with the reason, for a text window, a screen that is not there, another window's whole screen, or another dialog open. Esc, Refuse, a press outside the question, the top bar and a change of the screens refuse it.
- **The picture.** `Desk::whole` holds the window and its screen's cells before the safe area is taken off. `content`, `hit`, `draw` and `covered` follow it: the window is drawn over the screen's every cell, with no frame, and the bars, the launcher's icon and the on-screen keyboard leave that screen.
- **The other screens** keep their bars, windows and keys. A press there goes to their windows, and a press back on the granted screen brings its window in front again.
- **The end.** `Wm::end_whole(why)` gives the screen back, as do:
  - any Alt key of wm, Alt+F doing nothing else;
  - the window closing (`Wm::remove`, which `main.rs` now calls for a window gone);
  - a new layout of the screens (`relayout`, a safe area changed included).

  Each end calls `let_go`, so the pointer's next press is a press even when a finger was down at the end. The keys come back if they were open.
- **What the program hears.** `Wm::whole_news` holds what each program is to be told (`GRANTED`, `REFUSED`, `ENDED: why`). `main.rs` logs it as `[WM] WHOLE …`, and nothing calls `ask_whole` there until KRN's interface exists.
- **Host tests** in `tests/wm_host.rs`:
  - `a_pixel_window_gets_a_whole_screen_only_after_the_users_yes_and_gives_it_back` covers 720 × 1650, 1650 × 720, 1280 × 800 and 1279 × 799, at 100, 150 and 200 %, with and without the POCO's safe area (80 px at the top, radius 40). It checks the refusals, a grant by the keys and by a finger, the whole raster's cells, the pointer and keys going to the program, five ends with a finger held, and the first tap after each.
  - `a_whole_screen_leaves_the_other_screen_to_the_desk` covers two screens, 1280 × 800 and 720 × 1600.
  - All 91 tests pass on this cloud container (x86-64 Linux host, `rustc --edition=2021 --test`).
- **QEMU, x86-64, this container (TCG, 4 CPUs), at ab062838b:** the wm suite passed, 22 checks, rc 0. It exercises wm's windows closing through `Wm::remove`. No suite asks for a whole screen.

2026-12-16: plan item 3's command line, in `panelgrid/src/commands.rs`. No crate builds it yet: the program waits for KRN's interface and for MOB's generator on main.
- **The commands:** `list`, `start --screen NAME`, `show frames`, `show grid --step S [--offset O]`, `show checks --pitch P [--phase A|B]`, `phase A|B`, `hold`, `next`, `prev`, `play --interval-ms I [--passes N]`, `status` and `stop`.
- **The checks.** A line holds at most 128 printable ASCII bytes. Each number is checked against its range: step 2 to 128, offset below the step, pitch 1 to 64, interval 500 to 60000 ms, passes 1 to 100. An option given twice or not the command's own is refused, and so is a screen name that is not one.
- **Sessions.** `start` makes a session. Any command may name it with `--session N`, and one naming another session is refused as stale.
- **Repeated deliveries.** `--seq N` numbers a delivery: the same number again gets the first answer and changes nothing, and an older one is refused. A stale session's number is not kept.
- **Answers.** Each is one line, `OK …` with the session, the frame and the pattern, or `REFUSED: why`.
- **Host tests** in `tests/panelgrid_host.rs`: `the_commands_and_their_ranges` and `a_session_its_stale_commands_and_a_repeated_delivery`. Both pass on this container.

Not done:
- **The raster's last partial cell.** The grant covers whole cells: at 720 × 1650 and 100 %, 103 rows of 16 px leave the last 2 px rows to `main.rs`, whose pixel copy must reach the screen's raster when the grant is wired.
- **The interface and the program.** KRN's interface, the program `panelgrid` around its command line, its QEMU check and `docs/tools` wait for KRN's answer.
- **The phone's way out.** Its call from MOB's Power-key menu is `Wm::end_whole`, not wired yet.
- **The owner's list.** The grant without a question (plan item 2) is not done. It needs the program's name from the kernel's process list, never from the window's title.
