# 100005-APP-0203 — Shortcuts on the desk, pinned by holding a program in the touch launcher

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — (the launcher's tree is [100005-APP-0197](100005-APP-0197-wms-touch-mode.md)'s; a writable `data/` on a live boot is UPD's and STO's, as for [100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md)) · **Asked by:** MOB, for the maintainer's report on POCO release 21 ([100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md); `requests-APP.md`, "POCO touch launcher, shortcuts, sleep and new requests", second point) · **Roadmap:** 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

On a phone the programs a person uses most should be one tap away on the desk, not three levels down the menu. The maintainer asked that holding a program in the touch launcher pin it to the desk, as phones do.

## Plan

1. **The gesture.** Holding a leaf of the launcher's tree (a program, not a group) pins a shortcut to it and does not start it. The hold is cancelled when the finger moves away from the leaf, when the list scrolls, or when the screen turns. A tap on a leaf still starts it once.
2. **No duplicates.** A program already on the desk is not pinned again; the launcher says it is there.
3. **What is kept.** A shortcut keeps the program's identity in wm's catalogue (its name and its command, as `menu::catalogue` gives them), not a place in the tree.
   - At each start it is checked against the catalogue as it is then.
   - A program that moved to another group keeps its shortcut.
   - A missing program's shortcut is shown as missing and can be removed; a tap on it says why it does not start.
4. **Removal.** Holding a shortcut on the desk offers to remove it.
5. **Where they are kept.** In `data/wm.conf`, with the owner's other settings, as one validated line. Where `data/` cannot be written (a live boot), the shortcuts last for the session and the desk says so once (MC-12.3).
6. **Layout.** Shortcuts sit in the safe rectangle ([100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md)), on large targets whose size does not follow the text scale ([100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md)), in both orientations.

## Acceptance criteria

- Host tests:
  - the hold: pinned after the hold time, cancelled by a move, a scroll and a turn, a short tap starting once;
  - no duplicate;
  - the kept line read back, with a moved program and a missing one;
  - removal;
  - the session-only state when the file cannot be written.
- A QEMU check with `virtio-tablet` standing in for the panel (it is no phone, MC-12.1): a program pinned by a hold, started from the desk, removed; the shortcut kept after `wm` starts again.
- The phone: MOB's or the maintainer's run, recorded apart.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) (the launcher), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md).
- [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md).
