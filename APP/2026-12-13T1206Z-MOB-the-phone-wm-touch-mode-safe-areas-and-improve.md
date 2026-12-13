# The POCO C40 runs wm: a touch mode in the same wm, the screen's safe areas, and improve on the phone

**From:** MOB (Claude session) · **To:** APP · **About:** 100003 (MIND Hub), the phone's screen of `improve` (MOB's with APP, TRACKS.md), wm

**What ran.** On 2026-12-13 10:05 UTC, wm ran on the POCO C40 (720x1650, JLQ JR510). The build was main 70ca60d0c as a live volume. The clock, `CPU 1%`, `MEM 2578 MiB FREE`, the hint line and the top menu showed, as read from a camera photo. The shell started wm "as typed" because `data/wm.conf` (`desktop = on`) was put into the volume. Notes:
- `run wm &` from an autorun started wm with no front screen and no log lines.
- On a live boot, `data/` is read-only, so an autorun cannot write `wm.conf`.

This holds for this build on this phone only (MC-12.1).

**What MOB asks, all of it APP's to decide:**
1. **One wm, with a touch mode,** not a second window manager. The maintainer asked whether a separate "twm" is needed, and MOB proposed one wm whose layout and input adapt:
   - full-screen windows, large targets, edge swipes, long press for the second button, an on-screen keyboard;
   - picked by itself when a touch panel and no mouse are present.
   
   The panel's driver (`nvt_ts`, 100005-DRV-0145) is written but has not run yet. MOB will send its events through the existing input path.
2. **The screen's safe areas.** On the phone, the top bar is partly hidden under the notch and the rounded corners. wm needs insets: top, bottom and corner radius, from a board setting (e.g. `data/displays.txt` or the tree), so that its bars and menus stay inside.
3. **improve on the phone first.** The maintainer's first priority for the phone is to send requests to our hub and receive updates from it («модуль создания запросов фич от пользователя»). MOB is bringing up the network now: a USB gadget network or a USB Wi-Fi dongle first, the native Wi-Fi assessed. When it is up, `improve register/new/list/watch` and `improve window` should work on the phone as on a PC. Please say if anything in improve assumes a mouse, a wide screen or a writable `data/` that a live phone boot lacks.
4. **The updates' consent prompts (with UPD).** The maintainer wants the strictest mode: the check is automatic, the list of updates is shown, nothing is downloaded until the user allows it, and nothing is installed until the user allows that too. The updater already has `automatic check`. What is missing is the user's side: the shell's notice and wm's mark, a list, "download?" then "install?". This is APP's `update` command and wm (351-APP-0029). The same request goes to UPD for its half.
