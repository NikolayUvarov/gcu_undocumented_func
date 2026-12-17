# 205-APP-0194 — A pixel window for the recorder: an example program with a resizable picture, keys and the mouse, a bounded refresh and a clean return

**Type:** tools (`libmind/`, an example program) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 pointer responsiveness and recorder windows", 2026-12-14, third point; `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` on `internal-dev-messages`) · **Roadmap:** G, H / 205 · **Constitution:** MC-3.1, MC-11.5, MC-12.1, MC-12.3

## Problem

An external team ports a video recorder to MIND Core for the Orange Pi 4 Pro. The team owns the recorder's control interface. It needs a small, supported example of what a native program does to show a camera's picture:

- a pixel window that can be resized, through `mind::windowed` and `window.wit`;
- keyboard navigation and mouse input in that window;
- a refresh rate with a bound, so an idle view costs little;
- a clean return to the console;
- closing the view releases the display's buffers without stopping the picture's source.

`camera` ([158-APP-0043](158-APP-0043-the-camera-from-wm-and-console.md)) already shows a stream in a window. It is a whole program, though, not an example a port can start from, and nothing checks it for resizing, idling or reopening.

## Plan

1. **The example**, a short program in the repository (for instance `examples/pixwin`, or a program of its own), commented for a porter:
   - it opens a pixel window and takes each new size (`pixels_resized`);
   - it reads keys (arrows, Enter, Escape) and the pointer;
   - it draws a picture from a source, the camera through `video.wit` or a synthetic source when there is none;
   - it refreshes at most at a rate it is given, and not at all while nothing changes.
2. **Closing the view is not stopping the source.** The view and the source are separate parts, so a closed window gives back its surface while the source keeps running, and reopening attaches a new view to it. Whether a second client can read the same camera without opening it again is [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md)'s check.
3. **Back to the console** when the window is closed or the program ends, with nothing left on the screen.
4. **A guide page** (`docs/api`) that walks through the example and names what is measured and what is not.

## Acceptance criteria

- The example builds for x86-64 and aarch64.
- A QEMU check in a window of `wm`, with the synthetic source and with no camera:
  - resized twice;
  - keys and clicks reach it;
  - idle with nothing changing, its refresh count stays at zero;
  - closed and reopened, the source keeps running;
  - the memory it was lent is given back.
- The guide page in `docs/api`.
- Labelled as a QEMU and host result. The board is MOB's to run in an agreed window, and the recorder's own interface is the external team's.

## Progress

2026-12-16, on `claude/wizardly-franklin-kec1a9`, not landed:

- **The example** is [`pixwin/`](../pixwin/src/main.rs), commented for a porter, with the parts that need no system in [`pixwin/src/view.rs`](../pixwin/src/view.rs).
  - Its source: a camera through `video.wit` when one is lent, or its own synthetic source (`-s`), whose frames carry their numbers.
  - Its view: a pixel window opened as a `mind::windowed::Window`, with room for the screen. It takes each size `wm` asks for, reads the arrows, Enter, Esc and `q`, and puts a marker where a click was.
  - Its pace: a refresh only after a change, at most `-r` a second.
  - A closed view drops the `Window` (unmapped and removed) while the source goes on. With `-o` a new view opens after that many seconds, and without it the program ends.
  - Its `[PIXWIN]` lines count frames, refreshes, pauses and views.
  - It builds for x86-64 and aarch64 (`aarch64-unknown-none-softfloat`) with no warnings, and is in `02_build.sh`'s list.
- **Host tests:** [`tests/pixwin_host.rs`](../tests/pixwin_host.rs), 5 tests, pass.
- **The QEMU check** in `wm_suite`: `pixwin -s -r 5 -o 12` resized twice, arrows and a click, 3 s paused with the same pixels and 0 refreshes, the refresh bound, `stat`'s `MAPPED` falling by the surface when closed and back when opened again, the source further on, Esc.
  - Its first run (2026-12-16, QEMU TCG x86-64 in a container) found 1 refresh while paused: a frame that came before Enter waited for its turn under the bound and was drawn after the pause began, the old picture again. Fixed in `pixwin/src/view.rs`: `Pace` keeps the source's new frame (`fresh`) apart from the view's own changes, and a pause drops a waiting frame while a marker moved before Enter is still drawn (a host test added).
  - The second run passed: 44 refreshes in 13577 ms at most 5 a second, paused 4902 ms with the picture unchanged and 0 refreshes while the source went from frame 186 to 308, 4004 KiB of its surface unmapped when closed, opened again 12 s later. QEMU's result, not a board's (MC-12.1).
- **The guide** is [docs/api/pixel-window.md](../docs/api/pixel-window.md).
- **Found:** a pixel window gets `wm`'s cell under the pointer, not its pixel, and cannot know the cell's size. The marker is right at a scale of 100 % only. This was asked of `KRN` in [requests-KRN.md](requests-KRN.md#a-pointers-pixel-in-a-pixel-window-apps-2026-12-16-for-205-app-0194), as a new version of the surface's layout. KRN numbered it [205-KRN-0394](205-KRN-0394-a-pointers-pixel-in-a-pixel-window.md), and APP made it on this branch.
- **Returned from round 243** (`LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md`), the branch at 9d86adeff.
  - **The failure.** The x86 wm suite failed twice on x32-2. The pixwin check's click left `wm`'s pointer at cell 6,5. Then `every_entry_reacts` read System>Restart's question in the shell's window under it as `RESTA?T THE MACHINE? (Y/N)`, until its 12 s ran out.
  - **Why it passed here.** Since 205-KRN-0394 the check changes the scale after its last click, and a scale's change forgets the pointer.
  - **The fix,** at 7ffd0dc40, so the read does not hang on where the pointer is: the question and its `ASKED BY` line match with at most one cell read as `?` where the pointer covers a letter. The whole wm suite passed with it here, 22 checks (QEMU TCG x86-64, this session's container).

Not yet: the `wm` suite on aarch64 with the check.

## Related

- [205-APP-0193](205-APP-0193-the-pointer-ahead-of-the-background.md): the first half of the same request.
- [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md).
- [158-APP-0043](158-APP-0043-the-camera-from-wm-and-console.md).
- MOB's "A733 native recorder acceptance on the cardless board" in [requests-MOB.md](requests-MOB.md#a733-native-recorder-acceptance-on-the-cardless-board-2026-12-14).
