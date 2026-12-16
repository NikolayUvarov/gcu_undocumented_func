# 100005-APP-0197 — `wm`'s touch mode: one `wm` whose layout and input fit a finger

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 (P2 until 2026-12-16, raised for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)) · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md`, point 1, and `APP/2026-12-13T1702Z-MOB-the-phone-ran-wm-by-touch-rotation-and-rounded-corners.md`, point 3, on `internal-dev-messages`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

On 2026-12-13 the POCO C40 (720 × 1650) ran `wm` by touch: taps worked and a window dragged by its title. The maintainer's remark was that the targets are small for a finger. The maintainer asked whether a separate window manager is needed for touch. MOB proposed one `wm` whose layout and input adapt, and APP agrees: one `wm`, so every program, the menu, Settings and the aquarium work the same on a phone.

## Plan

1. **The mode.** `touch = auto | on | off` in `data/wm.conf` and Settings. `auto` turns it on when a touch panel gives input and no mouse has moved. Each change is logged.
2. **Larger targets.** In touch mode, wm's scale is chosen so that a title bar, a menu line and a button are at least about 7 mm high, from the screen's size where the board gives it, else from a board setting. The owner's explicit scale still wins.
3. **Full-screen windows.** A window opens full screen. The list of windows (Alt+Tab's) is a strip a finger can reach.
4. **Gestures** that need no keyboard:
   - a long press is the second button;
   - a swipe in from the left edge opens the menu;
   - a swipe up from the bottom edge opens the list of windows;
   - a swipe down from the top opens the notices.
5. **An on-screen keyboard** for a text field, shown when a window asks for text and no keyboard is attached. It sends keys through the same path a keyboard's take.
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
  - the keyboard's keys;
  - the launcher's tree: a group entered, back, close, a scroll, a program started once by a tap and not by a hold.
- A QEMU check with a touch device (`virtio-tablet` standing in for the panel; it is no phone, MC-12.1): the mode turns on, a window opens full screen, the menu opens by a swipe, the launcher's icon opens the tree and a program is started from it, a word is typed on the on-screen keyboard.
- The phone: MOB's or the maintainer's run, recorded apart.

## Related

- [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md) and [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md).
- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md), [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md).
