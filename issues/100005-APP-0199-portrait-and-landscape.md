# 100005-APP-0199 — Portrait and landscape: the picture and `wm`'s layout turned, chosen in the Power menu or by the phone's attitude

**Type:** tools (`wm/`, `shell/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** the compositor's turned output, `display.wit` 1.8 ([100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), made by MOB, reviewed by KRN); the touch panel's coordinates turned (MOB or DRV, `nvt_ts`); MOB's Power menu (100005-MOB-0062) and accelerometer (100005-MOB-0046) in `main` · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1702Z-…`, point 1; `APP/2026-12-13T1826Z-MOB-poco-c40-auto-rotation-lock-menu-toggle.md`, point 1, on `internal-dev-messages`) · **Roadmap:** 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asked for portrait and landscape modes on the phone, switched from the Power menu (Power held 2 to 5 s sends `KEY_MENU`, 100005-KRN-0382). MOB's accelerometer driver `jr510_accel` (SC7A20 on I2C5, 100005-MOB-0046) classifies the phone's attitude, so the turn can also follow the phone, with a lock.

## Plan

1. **Who turns what:**
   - the compositor turns the picture by 90° (KRN's, asked in `requests-KRN.md`);
   - the touch panel's coordinates turn with it (MOB's `nvt_ts`, or the input path, as MOB and KRN prefer);
   - `wm` lays itself out at the turned size: 720 × 1650 or 1650 × 720, with the safe areas turned ([100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md)).
2. **The choice:** `rotation = portrait | landscape | auto` in `data/wm.conf`. In MOB's Power menu, next to `wm`, `run tests`, `exit`, `shutdown` and `reboot`:
   - "Portrait" and "Landscape" set it by hand;
   - "Auto-rotate: on / locked" switches `auto`. When locked, the accelerometer's changes are ignored and the menu's choice still turns the screen.
3. **The turn keeps** the windows, the focus, the aquarium's simulation and the shell's text.

## Acceptance criteria

- Host tests: the layout at both sizes; the choice's round trip through `data/wm.conf`; the lock ignoring the accelerometer's changes.
- A QEMU check once the compositor turns: the desk laid out again at the turned size and a click landing where it is drawn.
- The phone: MOB's run, recorded apart.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100005-KRN-0382](../issues-done/100005-KRN-0382-a-menu-key-code.done).
