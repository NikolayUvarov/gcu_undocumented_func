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

## Related

- [205-APP-0193](205-APP-0193-the-pointer-ahead-of-the-background.md): the first half of the same request.
- [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md).
- [158-APP-0043](158-APP-0043-the-camera-from-wm-and-console.md).
- MOB's "A733 native recorder acceptance on the cardless board" in [requests-MOB.md](requests-MOB.md#a733-native-recorder-acceptance-on-the-cardless-board-2026-12-14).
