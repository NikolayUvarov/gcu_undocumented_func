# 100005-MOB-0071 — POCO C40 display sleep and a touch desktop

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [KRN](requests-KRN.md) and [APP](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md) integration review, phone run after presentation · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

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

## Integration progress, 2026-12-16

Display 1.9 on the bench supplies the acknowledged panel state and rotating margins. The presentation phone remains on release 21. APP owns the touch layout, [long-press shortcuts](100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md), [scaling](100005-APP-0204-wms-scale-on-a-phone.md) and [persistent sleep control](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md). The default here is to sleep.

The installed image includes improve. Its command line creates requests through a registered hub. The window lists and replies, with a touch form for a new request still pending. The local client, protocol and server checks used an isolated test hub. No request was filed with a live hub.

## Related

[100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md).
