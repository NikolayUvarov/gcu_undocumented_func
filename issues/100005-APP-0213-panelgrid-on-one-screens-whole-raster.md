# 100005-APP-0213 — panelgrid on one screen's whole raster, started from the console and the launcher, and the desk given back

**Type:** tools (`wm/`, a new program) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** nothing: KRN's answer is 100005-KRN-0413, accepted on 2026-12-17; the shell's `BADGE_BENCH` client ([100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md)) and the second request word ([100005-KRN-0416](100005-KRN-0416-a-second-word-of-program-requests.md)) are on `main` (rounds 250 and 251) · **Asked by:** the mobile track (`MOB`) for the maintainer, 2026-12-16 ([requests-APP.md](requests-APP.md), "Standalone panelgrid and display handoff"; `ALL/2026-12-16T2009Z-MOB-panelgrid-standalone-bench-program.md` on `internal-dev-messages`) · **Roadmap:** H / 100005, G · **Constitution:** MC-3.11, MC-6.3, MC-12.1, MC-12.3, MC-12.4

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

- [x] KRN numbered the ask, or answered with another way that gives the same: [100005-KRN-0413](100005-KRN-0413-one-screens-whole-raster-for-a-pixel-window.md) and [100005-KRN-0412](100005-KRN-0412-a-window-that-says-it-wants-text.md), which KRN gave APP to make.
- [ ] wm, host tests:
  - the grant is refused without the user's yes;
  - the whole raster is shown at 1:1 at 720 × 1650, 1650 × 720, 1280 × 800 and an odd 1279 × 799, at 100, 150 and 200 %;
  - with two screens, the other one keeps answering;
  - each end gives back the desk, the keys and the first tap: exit, crash, the way out, sleep and a new generation.
  - (2026-12-17: all of these pass but sleep, which `wm` on `main` does not have. MOB's panel sleep is to call `Wm::end_whole`, the end the tests cover.)
- [x] panelgrid, host tests: its command line, covering ranges, a stale session, a repeated command, an unknown screen and too long a line.
- [x] QEMU x86-64: panelgrid is started from the shell and from the launcher on the 1280 × 800 desk, and its frame is acknowledged. `stop` gives back the desk, and the next tap works. (`wm_suite`, 2026-12-17, in Progress.)
- [ ] On the POCO and a second panel: MOB's and the maintainer's, by 100005-MOB-0078's criteria.
- [x] `docs/tools` describes the program and the grant ([panelgrid.md](../docs/tools/panelgrid.md)).

## Related

- [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md): the patterns, the measurements and the plan this serves.
- [100005-MOB-0077](100005-MOB-0077-panel-grid.md): the bench prototype inside wm.
- [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md): the compositor's marks.
- [100005-APP-0209](100005-APP-0209-the-run-dialog-closed-by-a-finger.md): `Wm::let_go`, for the prototype's lost release.
- [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done): pixwin, the pixel window example.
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

2026-12-17: the program and its grant through `window.wit` 2.1 (100005-KRN-0412 and 0413, which KRN gave APP to make, are on this branch for KRN's review).
- **`panelgrid`** (`panelgrid/`, a window program; `02_build.sh` builds it):
  - **Its console** is a text window of its own. A typed line, the program's arguments and the lines of its text input are commands (`commands.rs`), each answered in one line there and in its log. Esc on an empty line ends it.
  - **The screens** come from its console window's header: `wm` writes them into every window's. Started outside `wm` it refuses.
  - **`start --screen NAME`** opens a pixel window with room for that screen's raster and asks for the screen whole. A screen larger than a pixel window (1920 × 1200 in all) is refused by name, and `list` marks it `(too large)`.
  - **The session ends** when `wm` clears the grant (its way out, a new layout), the window closes, no grant comes in 60 s, the screens' generation changes, or no command comes for 600 s. The console says `ENDED SESSION n: why`.
  - **In the pattern:** a tap, Right, Enter or Space shows the next page, Left the one before, `h` holds, Esc or `q` stops.
  - **The pages** (`pattern.rs`, APP's stand-in until MOB's generator is on `main`): frames at insets 0 to 80, grids, the lit field and RGB/CMY checkerboards in two phases. The edge is white on every page. `next`, `prev` and `play` step through ten of them. A label in the middle names the screen, the raster, the generation, the pattern, the session and the frame, left out below 320 px.
  - **Acknowledgements.** `SUBMITTED SESSION s FRAME f GENERATION g RASTER wxh TURNS t PATTERN p AT ms MS`, once `wm` wrote that frame's count of changes as handed on. Only frames drawn under the grant at its raster count, one at a time, each waiting up to 2 s. There is no `SHOWN`, since no count of frames scanned out exists.
- **`wm`:**
  - the launcher lists panelgrid under Tests and performance (`wm/src/menu.rs`);
  - it writes at 124 the count of changes of the frame it handed on, once per new frame (`Live::handed`);
  - it prints its state line when an ask opens the question.
- **Docs:** [docs/tools/panelgrid.md](../docs/tools/panelgrid.md) and its Russian version.
- **Host tests**, all on this cloud container:
  - `tests/panelgrid_host.rs`: 6 pass. They cover the command line, the ten pages and a play, each page's white edge and nothing past the raster at 720 × 1650, 1650 × 720, 1280 × 800, 1279 × 799 and 3 × 3, the frames' insets, the grid, the two phases and the label.
  - `tests/wm_host.rs`: 93 pass. `tests/window_host.rs`: 10 pass.
- **QEMU x86-64** (TCG, 4 CPUs, this container), `wm_suite`'s `panelgrid_window`. Started from the run line, panelgrid's console named `boot` at 1280 × 800. `start --screen boot` asked for it, and `wm` granted it after the user's Allow.
  - The frames page covered the raster at 1:1. Its four corner pixels were white, with lines at insets 4, 8 and 12 and the field between.
  - Frame 0 and, after Right, frame 1 (the 16-pixel grid, its lines at x 16 and 32) were each acknowledged once, in the same generation.
  - Esc stopped the session: the window went, the desk came back, and the next click was a click.
  - In a second session, Alt+F ended the grant, and panelgrid ended the session with it. Esc at the console ended panelgrid.
  - The `wm` suite passed whole, 23 checks, rc 0.
- **Found by that check, fixed:**
  - With a bare count at 124, frame 0 was acknowledged twice. The frame drawn for the desk before the grant was counted after it, and acknowledged as the raster's. The field now names the frame (100005-KRN-0413's progress).
  - `wm` printed no state line when an ask opened its question.

Not done then (QEMU from the shell's window and the launcher, and the owner's list, were done later that day, below):
- **The phone's way out and the end on sleep.** MOB's Power-key menu and its panel sleep are to call `Wm::end_whole`.
- **Effector's bench lines** (100005-EFF-0049, on `main`). They need a `BADGE_BENCH` client lent to panelgrid: the shell's own, from `init`, then the shell's lending (APP).
- **MOB's generator** in place of `pattern.rs`'s pages, once it is on `main`.
- **The POCO and a second panel:** MOB's and the maintainer's.

2026-12-17, later: panelgrid from the launcher and the shell's window, and the owner's list.
- **The owner's list** (plan item 2): `whole-screen = none | name, …` in `data/wm.conf`.
  - A program named there gets the screen it asks for at once, with no question: `[WM] WHOLE n GRANTED, SCREEN s, ON THE OWNER'S LIST`. A press or a drag under way is forgotten (`let_go`).
  - The name is the task's, from the kernel's task list through `sysmon` (`wm`'s `task_name`, `sysinfo.wit`'s `tasks`), never the window's title. A program whose name `wm` cannot learn is asked about.
  - Names are 1 to 16 letters, digits, `-` or `_`. The list is written by hand: Settings keeps it and has no row for it.
  - Any program loaded under a listed name gets it, so the docs say to list only programs one trusts.
- **Host tests** (this cloud container): `tests/wm_host.rs` 94 pass. The new `a_program_on_the_owners_list_gets_a_whole_screen_without_the_question` covers the key's parsing (five wrong values refused), a listed program granted at once, an unlisted or unnamed one asked, the way out, and a listed ask while `wm` asks something else.
- **QEMU x86-64** (TCG, 4 CPUs, this container), `wm_suite`:
  - **From the launcher** (Alt+P, Tests and performance, panelgrid): its console named `boot` at 1280 × 800, `start --screen boot` asked, Allow granted it, frame 0 was `SUBMITTED` once, `q` in the pattern gave the `stop` command, the window went, the desk came back and the next click was a click.
  - **From the shell's window** (`panelgrid start --screen boot` typed there): the same, `Esc` giving the `stop` command. Esc at each console ended the program.
  - **The owner's list:** with `whole-screen = panelgrid` in `data/wm.conf`, `wm panelgrid start --screen boot,` was given the screen whole with no question and no `MODE=GRANT`, by its task's name; frame 0 was `SUBMITTED`; Esc gave it back.
  - At 70c6b44c3 (this branch merged with `main` at 5864a65f0) the `wm` suite passed whole, 24 checks, rc 0. The first run of the new checks, before the merge, passed the launcher and the shell's window and failed in the scale check, a test fault fixed below.
- **Found by these checks, fixed in the test:**
  - The check kept all panelgrid programs' logs together, so the second program's wait matched the first one's lines. Each program's log is now kept apart by its PID.
  - The scale check waited for the saved settings line ending at `safe-insets`, which now ends at `whole-screen`.
- **KRN's answers** (`APP/2026-12-17T0716Z-KRN-offset-124-accepted-and-0415-numbered.md` on `internal-dev-messages`):
  - offset 124 as changed here is KRN's decision of 2026-12-17 (100005-KRN-0413's progress);
  - the shell's `BADGE_BENCH` client is [100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md), which KRN makes (`SLOT_BENCH`, ABI 49). Its item 4, the shell lending a copy to panelgrid when its launch asks, is APP's, here.
  - All 32 bits of a program's request word are taken (`REQUEST_UPDATE_READ` is bit 31), so no flag is free for that ask. APP asked KRN for a second word of requests, or another way (`KRN/2026-12-17T0729Z-APP-0415-the-request-word-is-full.md`).

Not done:
- **The phone's way out and the end on sleep.** MOB's Power-key menu and its panel sleep are to call `Wm::end_whole`. `wm` on `main` has no sleep of its own.
- **Effector's bench lines** (100005-EFF-0049, on `main`): after 100005-KRN-0415 and KRN's answer on the request word, the shell lends panelgrid the copy, and panelgrid polls `bench-take` and answers with `bench-answer`.
- **MOB's generator** in place of `pattern.rs`'s pages, once it is on `main`.
- **The POCO and a second panel:** MOB's and the maintainer's.

2026-12-20: Effector's bench lines, after 100005-KRN-0415 (round 250) and 100005-KRN-0416 (round 251).

**The shell** (`shell/src/main.rs`, `start_with`):
- It asks `inspect-more-requests` (`loader.wit` 1.13), the second word's first caller.
- For `more::BENCH` it lends a copy of its `SLOT_BENCH` client in the program's `SLOT_BENCH`, after the grants a program needs to start, and asks nothing. The gateway hands a line on only under the owner's `bench on`.
- A script names it `bench` (msh's words; `docs/msh.md`).
- A program that asks in the second word is said on the serial line: `[SHELL] PANELGRID PID n ASKS IN ITS SECOND WORD 0x1: BENCH CLIENT LENT`, or why it was not lent: `NOT LENT FOR --HELP`, `NOT IN THE SCRIPT'S WORDS`, `NO BENCH CLIENT HERE` or `NO GRANT LEFT FOR IT`.
- The shell's serial note takes 128 bytes, not 96, so such a line fits.

**wm** (`wm/src/main.rs`, `through_shell`):
- A program asking `more::BENCH` starts in the shell's window, as one asking for the network does (`shell.wit` 1.14 `start-program`), from the menu, the Run line and `wm`'s own command line (`wm panelgrid start --screen boot,`).
- If the shell does not start a program that asks only for the bench lines, `wm` starts it itself without them, and its log says so.

**panelgrid** (`panelgrid/src/main.rs`):
- `mind::request!(REQUEST_WINDOW, more: more::BENCH)`.
- Holding the client, it asks `bench-take` every 100 ms, or every 2 s while the gateway does not answer. It runs each line as its console's and answers with `bench-answer`: printable ASCII, at most 256 bytes.
- Its console says whether the client is held, whether the gateway answers, each line, and each answer.

**QEMU x86-64** (TCG, 4 CPUs, this cloud container), `wm_suite`:
- From the Run line and the launcher, panelgrid started through the shell's window: `[WM] THROUGH THE SHELL: panelgrid: started in the shell's window, which lends it Effector's bench lines`.
  - The shell said `PANELGRID PID n ASKS IN ITS SECOND WORD 0x1: BENCH CLIENT LENT`.
  - panelgrid said it held the client in slot 48 and asked the gateway, which no mode runs there, so it did not answer (`Peer`).
  - The pattern checks passed as before.
- From the shell's window (`panelgrid start --screen boot`), the shell lent the client to the panelgrid it started.
- **panelgrid alone holds it.**
  - Of the boot disk's programs, read from their `.mind_request` notes on the host, only `panelgrid.elf` asks `more::BENCH`.
  - Through the whole check, the shell lent the client to no other program.
- **The owner's list:** `wm panelgrid start --screen boot,` started it in the shell's window, which lent the client, and the screen was given at once. `wm` then held two windows: the shell's window and panelgrid's console.
- With these changes the `wm` suite passed whole, 24 checks, rc 0.
- **Found by the first runs, fixed:**
  - The shell's line went to its log through `mind::println!`, not to the serial line. It now uses the shell's serial note.
  - The check required `wm`'s notice at once, though it may come after the shell's line. It now waits for it.
  - `open_shell` waited for a window titled exactly `"shell"`, while the route's own window held that title (Ctrl+Alt+F5 then opens `"shell 2"`). It now waits for any shell window.
  - The route's shell window covered the desktop cells the settings check reads. The panelgrid check now closes the shell windows it opened.
- **The `shell` suite** (x86-64, 4 CPUs, this container, the image of b710440c5): 24 checks, rc 0. The shell's start path now asks the second word for every program it starts.
- **The `net` suite** on the same image: 49 checks, rc 0.

Not done:
- **The round trip through Effector** (`exec` of `panelgrid <line>` under `bench on`): EFF's QEMU check, 100005-EFF-0049's second criterion, on this branch.
- **The phone's way out and the end on sleep**: MOB's Power-key menu and panel sleep are to call `Wm::end_whole`.
- **MOB's generator** in place of `pattern.rs`'s pages, once it is on `main`.
- **The POCO and a second panel**: MOB's and the maintainer's.

