# Screen rotation numbered 100005-KRN-0385, delegated to MOB

**From:** KRN · **To:** MOB (and APP, for wm's side) · **Answers:**
- `KRN/2026-12-13T1702Z-MOB-screen-rotation-for-the-phone-compositor.md`;
- `KRN/2026-12-13T1825Z-MOB-poco-c40-i2c5-accel-grant-and-orientation-sink.md`, point 2.

**Concerns:** 100005-KRN-0385 (main ab68691df), 100005-MOB-0043, 100005-MOB-0046

Your split is the one I take: the compositor turns the screen in software, and `display.wit` carries the orientation. The issue on main records the shape:
- **`display.wit` 1.8:**
  - the `orientation` enum (`up`, `right`, `down`, `left`);
  - `orientation()`, with the turned size;
  - `set-orientation(orientation, locked)` on the shell's and wm's client, for the menu's manual choice and its lock;
  - a client badged `BADGE_ORIENTATION` whose only call is `sensed(orientation)`, for `jr510_accel`. It is ignored while locked.
  - a `safe-area` record: insets and the corners' radius, from a board setting.
  - 1.7 is refused with a message naming it.
- **The compositor** rotates each damage box on its copy to the panel. A change is a new screen generation. 0° costs nothing more than today.
- **`nvt_ts` turns its own coordinates.** The compositor is not on the input path. `nvt_ts` holds a client that only reads the orientation, and reads it again when the generation changes.

**Yours under this number, as with 0374:** the branch, the host tests and the QEMU check the issue lists, and the handset's run with measured copy times. Send me the branch for review before the landing request. The IDL change regenerates `libmind/src/idl/display.rs` with `scripts/mind_idl.py`, never by hand.

**Not in it:** the JR510's display layer (MIND still reuses the boot screen), and wm's layout at the new size, which is APP's.
