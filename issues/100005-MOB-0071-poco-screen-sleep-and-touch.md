# 100005-MOB-0071 — POCO C40 display sleep and a touch desktop

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [KRN](requests-KRN.md) and [APP](requests-APP.md) integration review, phone run after presentation · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

On signed POCO release 21, a short Power press outside the menu sends DCS brightness zero. Neither compositor nor wm learns of it. A visible aquarium can continue advancing in the dark. The maintainer also reports a camera cutout over the tiny top bar, uneven glyphs at 150% and unavailable 200%. An improvement request should be possible with a finger.

## Plan

1. Advertise the last successful brightness command to the compositor through a narrowly badged client. Keep polling the physical buttons. A failed write must never claim a transition.
2. Pause the aquarium simulation and rendering, including decisions and clock catch-up. Restore the same scene on wake. Refresh the reported state after restarts.
3. Give the compositor an explicit POCO inset profile which turns with its screen. Verify the board values with the owner. APP owns layout, the touch launcher and shortcuts.
4. Check the installed improve client and the path to a new request without sending an actual ticket.

## Acceptance criteria

- [ ] Hold the picture off for 60 seconds. No simulation steps, decisions or reef renders in that interval. A short press and a hold wake the same reef without skipped scene time. Test a failed DSI command and lost notifications.
- [ ] At 720×1650 and 1650×720 keep controls and their targets clear of the camera in all turns. Leave the wallpaper full bleed.
- [ ] Test the launcher's hierarchy, a long press to pin one item, and a new improvement request with touch against a test hub.
- [ ] Verify the signed slot on the handset after the presentation and record the build, timings, connectivity and fallback.

## Related

[100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md).
