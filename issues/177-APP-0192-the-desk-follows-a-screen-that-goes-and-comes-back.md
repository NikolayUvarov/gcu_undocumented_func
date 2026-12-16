# 177-APP-0192 — `wm`'s desk follows a screen that goes and comes back

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** the display path's report of a screen removed and returned (KRN and DRV: [requests-KRN.md, "Ryzen desktop generation"](requests-KRN.md#ryzen-desktop-generation-mob-2026-12-14), MOB's; the upstream event is missing today) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Ryzen desktop resize", 2026-12-14) · **Roadmap:** H / 177, 213 · **Constitution:** MC-12.1, MC-12.3

## Problem

On the Ryzen, [boot 151](../issues-audit/2026-12-14-ryzen-hardware-audit.md#firmware-display-replug) reproduced the maintainer's report:

- the USB-C screen was out for 11.7 s while HDMI stayed lit;
- `wm`'s desk kept its two-screen size, 3926 × 1600, all that time, so the windows and the pointer could be on the screen that was gone.

`wm` already lays out a new desk when `display.wit` gives a new generation ([177-APP-0094](177-APP-0094-wm-over-several-monitors.md)). No generation comes, because nothing below `wm` reports the screen's removal or return yet.

## Plan

1. **Once the display path reports it** (DRV's driver, KRN's `display` service; the change is theirs), `wm` takes the new generation as it does at start:
   - the desk is recomputed to what is visible, here HDMI's 1366 × 768;
   - each window on the screen that went is moved onto one that stays, whole where it fits;
   - the pointer is put back on a screen (177-KRN-0347).
2. **The way back.** When the screen returns, the two-screen layout comes back: each window goes back to the screen it was on, remembered by the screen's name while it is away.
3. **The owner's settings kept:** the scale and the screens' places as the owner set them.

## Acceptance criteria

- Host tests of the layout:
  - a screen removed, then returned, with windows on both;
  - a window larger than the screen that stays;
  - the pointer on the screen that went;
  - the scale and the places kept.
- A QEMU check with two outputs, one taken away and given back, if QEMU's display can do that. If it cannot, the issue says so and the check is the host tests plus the board.
- On the Ryzen, by MOB or the maintainer: 3926 × 1600 to 1366 × 768 and back, windows and pointer reachable all the time, recorded with the screens' generations.

## Related

- [177-APP-0094](177-APP-0094-wm-over-several-monitors.md), [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md), [213](213-amd-ryzen-pc.md).
