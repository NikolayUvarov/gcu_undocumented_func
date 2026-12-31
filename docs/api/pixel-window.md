# A pixel window: the `pixwin` example

**Issue:** [205-APP-0194](../../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done) · **Program:** [`pixwin/`](../../pixwin/src/main.rs) · **Interfaces:** `idl/window.wit` 2.0 (through `mind::windowed::Window`), `idl/video.wit` (the camera, when one is lent) · **Constitution:** MC-3.1, MC-11.5, MC-12.1, MC-12.3

`pixwin` is a short program to start a port from: a program that shows a picture in a window of `wm`, takes the sizes the window manager gives it, reads keys and the mouse, refreshes at a bounded rate, and lets its window close without stopping what feeds it. It was written for a video recorder that an external team ports to MIND Core. The recorder's own control interface is that team's, and this page names none of it.

## Running it

From `wm`'s run line (Alt+R) or the shell's window in `wm`:

```text
pixwin [-r refreshes/s] [-z WxH] [-f frames/s] [-s | -c n] [-o seconds]
```

| Option | Meaning | Default |
|---|---|---|
| `-r` | at most this many refreshes of the window a second (1 to 60) | 10 |
| `-z` | the source's frame size, which is the window's first size | 320x240 |
| `-f` | the source's frames a second | 25 for the synthetic source, 10 for a camera |
| `-s` | the synthetic source, even with a camera lent | a camera when one was lent and the gateway lists one |
| `-c n` | camera `n` | camera 0 |
| `-o` | a window the manager closed opens again after this many seconds, the source still running | closing the window ends `pixwin` |

Keys in its window: the arrows move a marker 8 pixels, a click puts it under the pointer, Enter pauses and resumes the picture, and Esc or `q` ends the program. Started outside `wm`, it says it needs a window and ends with status 1.

## Its three parts

The program keeps three things apart, and a port should too:

1. **The source** (`Feed` in `main.rs`) gives frames at its own rate, whether anyone looks or not.
   - A camera is read through the video gateway's client in `SLOT_CAMERA`, which `wm` lends to a program whose `mind::request!` names `REQUEST_CAMERA`. Each `video::read` lends the gateway a shared buffer and waits for the next frame, so a camera paces the program's loop.
   - The synthetic source draws four moving bars and, under them, the frame's number in 32 cells. Frame *n* is due *n* periods after the start, so its number says how far the source has run.
2. **The view** (`View`) is a pixel window opened with `mind::windowed::Window::open` on the broker client in `SLOT_WINDOW`.
   - It is opened with room for the whole screen (`BootInfo`'s width and height), so the manager can give it any size up to that. If the broker has no memory for that, it is opened at the source's size.
   - A size the manager asks for (`Surface::wanted`) is taken with `Surface::set_size`, and the frame is fitted to it again: scaled whole, its aspect kept, in the middle.
   - Keys and the pointer come as `common/abi.rs` event words from `Window::event`. A pointer event's position (`pointer_absolute_fields`) is a pixel of the view's content, whatever `wm`'s scale: `wm` maps the pointer's pixel of its grid through its cell size and the content's place in the window (`window.wit` 2.0, [205-KRN-0394](../../issues-done/205-KRN-0394-a-pointers-pixel-in-a-pixel-window.done)). A text window's events name a cell instead.
   - `pixwin` gives the broker an endpoint of its own (`window.wit`'s `wake`), and the manager sends a short message on it when it queues input. A wait listens on it in slices of 50 ms, so a wake missed while the program was busy costs at most that much.
3. **The pace** (`Pace` in `view.rs`) draws the view only after something changed (a new frame while not paused, the marker, a new size, a new view), and no sooner than 1/`-r` of a second after the last draw. A window the manager hides (no manager attached) is not drawn until it is shown again.

The parts that need no system are in [`pixwin/src/view.rs`](../../pixwin/src/view.rs): the options, the synthetic picture and clock, the fitting, the drawing, the marker and the pace. [`tests/pixwin_host.rs`](../../tests/pixwin_host.rs) tests them on the host.

## Closing the view is not stopping the source

A program that opens its window with `mind::windowed::pixels` ends when the manager closes the window. `pixwin` opens its view as a `Window` value instead:

- When the manager closes it (Alt+W), the program drops the `Window`. Its memory is unmapped and the window is removed from the broker, which frees it once the manager has listed the windows without it.
- The source goes on: a camera's stream stays open and its frames are still read, and the synthetic clock keeps running.
- With `-o`, a new `Window` opens after that many seconds and shows the source as it is then. A recorder's preview would open on its control's word instead. If no manager shows the new window (`wm` ended and closed every window), `pixwin` ends rather than run unseen.
- A program that must ask its user first keeps its window instead (`window.wit` 2.2): `mind::windowed::closes_itself()` once at the start, then `closing()` in its loop, which is true once for each close and has to be called, as the program's waits return at once until it is. The program then ends, or calls `stays()`. `edit`, `calc` and `fm` do so (000-APP-0323).
- Esc or `q` ends the program. It removes its window and closes the camera's stream, and `wm` takes the window off the screen.

## What it logs

`pixwin` prints `[PIXWIN]` lines, which `logs <pid>` shows:

- `SOURCE …` once: the source, its size and rate, the refresh bound and `-o`;
- `VIEW n OPENED: WINDOW id, WxH WITH ROOM FOR WxH; THE SOURCE AT FRAME f` and `VIEW n SIZE WxH`;
- `KEY …: MARKER x,y` and `CLICK AT PIXEL x,y: MARKER x,y`;
- `PAUSED AT SOURCE FRAME f`, then `RESUMED AFTER t MS: r REFRESHES WHILE PAUSED, THE SOURCE FROM FRAME a TO b`;
- `VIEW n CLOSED AFTER t MS: r REFRESHES, ITS SURFACE GIVEN BACK; THE SOURCE AT FRAME f`, then `GOING ON` (with `-o`) or `STOPPED`;
- `ENDED AFTER …` with the source's frames, the views and the refreshes.

## What is checked, and where

- **Host:** `tests/pixwin_host.rs` covers the options and their bounds, the synthetic frames and their numbers, the fitting and drawing (at its own size a frame is copied), the marker, and the pace: at most 5 refreshes in a second of changes every millisecond at `-r 5`, and none in ten idle seconds.
- **QEMU:** `wm_suite` in `tests/qemu_smoke.py` runs `pixwin -s -r 5 -o 12` in a window of `wm`, on a 1280 × 800 screen with no camera. It checks that:
  - the window is resized to the left half (624 × 736) and back to 320 × 240 (Alt+0), and the bars fill it each time;
  - the arrows and a click reach it. A click at 100 % and one at 150 % (cells of 12 × 24) each name the content's pixel under the pointer: it lies in the content's cell under the pointer's cell, and with the pointer moved off, the screen shows the marker's white at the click's pixel;
  - the picture moves, and paused for 3 s the window's pixels stay the same, with 0 refreshes while the source ran on;
  - at most 5 refreshes a second over the view's life;
  - closed, `stat`'s `MAPPED` for the program falls by the surface (at least 1280 × 800 × 4 bytes) while the source goes on;
  - 12 s later a new window opens with the source more than 11 seconds further on, and `MAPPED` is back where it was;
  - Esc ends the program and its window goes.

These are QEMU and host results, on the configurations those runs name (MC-12.1). They say nothing of a board. The Orange Pi 4 Pro's run is MOB's, in a window agreed with the operator, and the recorder's own interface is the external team's.

## What it does not do yet

- **The camera path is checked in QEMU beside a recorder only:** the `cameras` suite's `cameras_beside_check` ([205-APP-0195](../../issues-done/205-APP-0195-the-native-recorders-integration-checks.done)) runs `pixwin -c 0` in `wm` while `camera` records the same synthetic camera. pixwin then follows that stream (`video.wit` 1.3 `follow`, [205-DRV-0166](../../issues-done/205-DRV-0166-a-second-reader-of-one-camera.done)) at the recorder's size and rate, and ends with it. A camera that pixwin opens itself is not checked.
- **No damage rectangles.** Every refresh redraws the whole view and says so (`Surface::changed(None)`). A port that moves only a small part of the picture can name the rectangle instead.
