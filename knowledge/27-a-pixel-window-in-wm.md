# A pixel window in `wm`: what the recorder's example found

What [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done) learned while writing `pixwin`, a pixel window to start a port from ([docs/api/pixel-window.md](../docs/api/pixel-window.md)). These are findings about `wm`'s pixel windows and about checking them in QEMU. They hold for QEMU TCG on x86-64 in this track's containers, not for a board (MC-12.1).

## A pointer's cell is not its pixel

- **Seen.** Before `window.wit` 2.0, a pixel window got the pointer as `wm`'s cell under it, not as a pixel of its content. It could not know the cell's size, so a click's marker was in the right place only at a scale of 100 %.
  - Source: `pixwin`'s marker in the `wm` suite, 2026-12-16, at scales other than 100 %.
- **Answer.** [205-KRN-0394](../issues-done/205-KRN-0394-a-pointers-pixel-in-a-pixel-window.done) gives a pixel window its events in pixels of its content: `window.wit` 2.0, the header's `O_LAYOUT`, and a pointer word of 12 bits per axis. `wm` turns the pointer's pixel on the screen into the content's pixel. APP made it, KRN reviewed it.

## A bounded refresh and a pause

- **Seen.** The first QEMU run found 1 refresh while the view was paused. A source frame that came just before Enter waited for its turn under the refresh bound. It was then drawn after the pause had begun: the same picture again, but a refresh.
  - Source: the `wm` suite's pixwin check, 2026-12-16, QEMU TCG x86-64 in this track's container.
- **Why.** One "something changed" flag held both the source's new frame and the view's own changes (its size, its marker), so a pause could not drop the one and keep the other.
- **Fix.** `Pace` (`pixwin/src/view.rs`) keeps the source's new frame (`fresh`) apart from the view's changes. A pause drops a waiting frame, while a marker moved before Enter is still drawn. A host test in `tests/pixwin_host.rs` covers it.
- **After it.** 44 refreshes in 13 577 ms at most 5 a second; paused 4902 ms with the picture unchanged and 0 refreshes while the source went from frame 186 to 308. QEMU's numbers.

## Memory given back

A view closed drops its `mind::windowed::Window`: the surface is unmapped and the window removed, while the source goes on. In the same run, `stat`'s `MAPPED` fell by 4004 KiB, the surface, when the view closed, and rose again when it opened 12 s later.

## A check that reads the desk under the pointer

- **Seen.** The x86 `wm` suite failed twice on the gate's machine x32-2 (round 243, `LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md` on `internal-dev-messages`).
  - The pixwin check's click left `wm`'s pointer at cell 6,5.
  - A later check read System > Restart's question in the shell's window under it as `RESTA?T THE MACHINE? (Y/N)` and waited until its 12 s ran out.
- **Why it passed in the container.** Since 205-KRN-0394 the check changes the scale after its last click, and a change of scale forgets the pointer. On x32-2 the order of events left the pointer in place.
- **Fix** (7ffd0dc40). The question and its `ASKED BY` line match with at most one cell read as `?` where the pointer covers a letter. A check that reads `wm`'s cells should not depend on where the pointer was left.

## Not known

- Any of this on a board: the A733 run is MOB's, in a window agreed with the operator.
- The rate at which a camera, not the synthetic source, paces the loop in a pixel window.
