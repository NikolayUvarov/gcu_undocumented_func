# 100005-MOB-0076 — POCO C40 status on both sides of the front camera

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [APP](requests-APP.md#poco-status-beside-the-camera), [KRN](requests-KRN.md#poco-c40-fuel-gauge-access), [PRT](requests-PRT.md#poco-c40-battery-status) for the live battery · **Roadmap:** H / 100005 · **Constitution:** MC-3.3, MC-3.11, MC-12.1, MC-12.3

## Problem

The maintainer wants status information on both sides of the camera.
The enrolled POCO currently excludes 80 full rows of pixels at the top.
Its boot log reports no battery service. A reading at the charging screen
does not tell the desktop the present charge.

## Plan

1. Keep ordinary controls inside APP's safe rectangle. Use two smaller
   read-only regions on the camera edge of the known panel. Preserve the
   compositor's marks for Effector, Link, the camera and capture.
2. Put local time and interface state on the left, CPU use and battery
   percentage on the right. An interface being up does not establish
   internet access or an active Effector session. Omit unavailable data.
3. Read the SH366101 via a dedicated service when the kernel grants the
   board bus. Keep charger control and device registers out of wm.

## Acceptance criteria

- [ ] Check the real panel with the indicators on and off. Keep the
  camera, curved corners and trusted marks clear at 100%, 150% and 200%.
  Check all turns, manual insets and a different screen without a notch.
- [ ] Verify the local clock, network up and down, CPU delta, recent charge
  and missing readings. No old charge after loss of the service.
- [ ] No extra screen wake, polling per frame or touch target under the
  camera. Check the desk, launcher and aquarium.

## Board evidence, 2026-12-16

The local frost V13.0.17.0.RGFRUXM vendor image gives a 720 by 1650
native panel. DevicesAndroidOverlay describes a centred 80 by 49 pixel
cutout, 49 pixel portrait status height and corner radii of 68 pixels.
DevicesOverlay agrees on the width and height. The central exclusion is
x in [320,400), y in [0,49). These are the vendor profile's values.
Keep the compositor's more conservative 80 pixel top inset pending a
physical check. Its present radius of 40 is smaller than the vendor's.

## Related

[POCO desktop](100005-MOB-0071-poco-screen-sleep-and-touch.md),
[safe areas](100005-APP-0198-the-screens-safe-areas.md),
[power](100005-MOB-0072-poco-power-off.md),
[battery](211-PRT-0008-the-battery-behind-the-embedded-controller.md).
