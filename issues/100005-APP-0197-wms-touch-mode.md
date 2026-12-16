# 100005-APP-0197 — `wm`'s touch mode: one `wm` whose layout and input fit a finger

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 (P2 until 2026-12-16, raised for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)) · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md`, point 1, and `APP/2026-12-13T1702Z-MOB-the-phone-ran-wm-by-touch-rotation-and-rounded-corners.md`, point 3, on `internal-dev-messages`; item 5's keyboard by touch, `APP/2026-12-16T0541Z-MOB-poco-touch-keyboard-toggle.md`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

On 2026-12-13 the POCO C40 (720 × 1650) ran `wm` by touch: taps worked and a window dragged by its title. The maintainer's remark was that the targets are small for a finger. The maintainer asked whether a separate window manager is needed for touch. MOB proposed one `wm` whose layout and input adapt, and APP agrees: one `wm`, so every program, the menu, Settings and the aquarium work the same on a phone.

## Plan

1. **The mode.** `touch = auto | on | off` in `data/wm.conf` and Settings. `auto` turns it on when the native panel stands upright (taller than wide, as BootInfo gives it), as a phone's does. Each change is logged.
   - Changed on 2026-12-16 from "when a touch panel gives input and no mouse has moved": the input reaching wm cannot tell a finger from a pointer (QEMU's tablet and a touchpad give absolute positions too, and the ABI has no touch flag). A touch flag from the input path would be KRN's and DRV's; until then the owner sets `on` or `off` where the panel's shape misleads.
2. **Larger targets.** In touch mode, wm's scale is chosen so that a title bar, a menu line and a button are at least about 7 mm high, from the screen's size where the board gives it, else from a board setting. The owner's explicit scale still wins.
3. **Full-screen windows.** A window opens full screen. The list of windows (Alt+Tab's) is a strip a finger can reach.
4. **Gestures** that need no keyboard:
   - a long press is the second button;
   - a swipe in from the left edge opens the menu;
   - a swipe up from the bottom edge opens the list of windows;
   - a swipe down from the top opens the notices.
5. **An on-screen keyboard** for a text field, shown when a window asks for text and no keyboard is attached. It sends keys through the same path a keyboard's take.
   - **Opened and hidden by touch** (MOB, for the maintainer, 2026-12-16, `requests-APP.md`, "A keyboard one can both open and dismiss by touch"): a visible keyboard control reachable by touch even when no window asks for text, so that a client that never asks can be typed into; Hide on the keyboard itself, and a way to open it again with no physical key.
   - A dismissal sticks while the same field is edited; it opens again when asked, or when another field needs it.
   - Neither opening nor hiding submits, clicks through to a window, changes the focus, moves the caret or drops text.
   - It covers the shell's window, Run and `improve window`'s new request form ([100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md)); its controls stay clear of the cutout and the corners ([100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md)), and the line being edited stays visible above it.
   - Russian, English, digits, punctuation, Backspace, Space and Enter; the hardware keyboard and the ordinary desktop as they are.
6. **The phone's keys** stay as MOB's Power menu sends them (100005-MOB-0062, 100005-KRN-0382).
7. **The touch launcher** (the maintainer's report on POCO release 21, [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md), 2026-12-16):
   - one large system icon opens it;
   - it is a tree of wm's catalogue as it is (`menu::catalogue` and `with_shell`), with back, close and scrolling, on large targets;
   - a tap on a group enters it, and a tap on a program starts it once;
   - holding a program pins it to the desk ([100005-APP-0203](100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md));
   - it stays inside the safe rectangle in every turn ([100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md));
   - its targets' size does not follow the text's scale ([100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md));
   - the pointer's and the keyboard's menus stay as they are.

## Acceptance criteria

- Host tests:
  - the mode's choice from `auto`, `on` and `off`;
  - the scale it picks for 720 × 1650 and 1650 × 720;
  - each gesture from a sequence of touches, long press included;
  - the keyboard's keys; opened and hidden by touch with no click through, the focus, the caret and the text kept, a dismissal kept for the field; both orientations at 100 %, 150 % and 200 %, a turn with it open, a press whose target goes away;
  - the launcher's tree: a group entered, back, close, a scroll, a program started once by a tap and not by a hold.
- A QEMU check with a touch device (`virtio-tablet` standing in for the panel; it is no phone, MC-12.1): the mode turns on, a window opens full screen, the menu opens by a swipe, the launcher's icon opens the tree and a program is started from it, a word is typed on the on-screen keyboard.
- The phone: MOB's or the maintainer's run, recorded apart.

## Progress

- **2026-12-16: item 1 and item 7 (the launcher), with [100005-APP-0203](100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md).**
  - `wm/src/launcher.rs`: the mode (`touch_on`), the icon and the launcher's tree.
    - The icon is one large target at the desk's bottom left; the launcher is a list of wm's catalogue (`menu::catalogue`, with the shell's programs) inside the first screen, under a head with back, the path and close.
    - Each row and button is at least `TARGET_PX` = 72 pixels high and wide (about 7 mm at the POCO's 268 ppi), in cells, so the size follows the panel's pixels, not the text's scale: 5 x 3 cells at 200 %, 9 x 5 at 100 %.
    - A tap enters a group, starts a program once, goes back or closes; a press that moves past 16 pixels scrolls the list and starts nothing; a program held 500 ms still is pinned when the finger lifts and is not started. The wheel and the keys (arrows, PgUp/PgDn, Enter, Left/Backspace, Esc) work too.
  - `data/wm.conf` gains `touch = auto|on|off`; Settings, Screen, gains the row Touch. `[WM] TOUCH ON|OFF (<setting>, THE PANEL WxH)` is logged at start and at each change.
  - wm's main loop calls `Wm::tick` each pass, so a hold is marked while the finger stays down.
  - Not done: the larger scale chosen from the panel's size (item 2), full-screen windows (item 3), gestures (item 4), the on-screen keyboard (item 5), the safe rectangle (waits for display 1.9 on `main`, [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md)).
  - Evidence: QEMU (TCG, x86-64, in this session's container), 2026-12-16: the `tablet` suite's touch check, QEMU's VirtIO tablet standing in for a panel (it is no phone, MC-12.1): `touch = on` logged `[WM] TOUCH ON (ON, THE PANEL 1280X800)`, the icon opened the launcher, a tap entered Files; the `wm` suite's Settings check: the Touch row turned the mode on and off, then auto, kept in `data/wm.conf`. Host tests: `tests/wm_host.rs`, 76 tests, pass (`the_touch_launcher`, `shortcuts_kept_found_and_said`, `a_program_pinned_started_and_removed_by_touch`, `settings_reflow_on_a_phone`).
  - Found by the QEMU check: the catalogue read in the background after `wm` starts changed under an open launcher, so a tap could land on an entry that was not there yet. The launcher, like the menu, is no longer changed while it is open.

## Related

- [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md) and [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md), [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md).
