# 100005-MOB-0076 — POCO C40 status on both sides of the front camera

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** B154 percentage seen beside the cutout (2026-12-30 UTC) · **Blocked by:** [rotation and placement checks](100005-MOB-0077-panel-grid.md) · **Roadmap:** H / 100005 · **Constitution:** MC-3.3, MC-3.11, MC-12.1, MC-12.3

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

[100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md) tracks compositor marks. Keep the 68 px corner in wm only until KRN clears the marks. APP reviewed the status integration on the host and requested a lighter retry on missing margins after rotation.


[POCO desktop](100005-MOB-0071-poco-screen-sleep-and-touch.md),
[safe areas](100005-APP-0198-the-screens-safe-areas.md),
[power](100005-MOB-0072-poco-power-off.md),
[battery](211-PRT-0008-the-battery-behind-the-embedded-controller.md).

## Bench integration, 2026-12-16

MOB integrated APP's safe rectangle in `2a55a0bb3` and the two status
regions in `fa2280375` on `codex/100005-MOB-0076-poco-status`. Both went
into fast-test through `fda2683c3`. The phone still has signed 28.

- Leave `safe-area = on` and `safe-insets = auto` for the board values.
  The strip requires one enrolled screen with known dimensions and one
  80 px camera edge. Manual insets or disabling the safe area suppress it.
  The normal controls use the inset exactly once. A missing reading after
  a turn reserves both possible camera edges until the profile returns.
- Time and USB or Wi-Fi share one side. CPU and charge share the other.
  The sides become upright stacks in landscape. USB is the gadget link,
  Wi-Fi is the joined state. Only the compositor draws the Effector mark.
  The clock and CPU counters are shared with the wallpaper. New desktop
  samples pause with the panel. Battery polls reject missing, invalid or
  stale readings. The runtime gauge still depends on KRN and PRT.
- The wm release built for AArch64 and x86-64. Host results on the MOB
  branch were 7 POCO, 91 wm, 5 panel and 59 aquarium tests. The layout
  check used four turns, scales 100, 150 and 200 percent and radii 40
  and 68, including the maximum lengths for CPU, charge and both links.
  A separate local redraw check used the desktop, launcher and keyboard
  at all turns and scales, then removed the readings. No old text remained.
  The sample percentages were synthetic. Physical readings, service grants,
  display geometry and suspend/resume on the handset remain to be verified.

## POCO C40, confirmed release 30, 2026-12-17 (Moscow)

The [external camera run](100005-MOB-0077-panel-grid.md) showed the time
and USB to the left of the notch and a changing CPU load to its right.
The compositor dot remained visible. The clock advanced between shots.
This checks the current portrait layout only. The log said
`battery NOT STARTED: NO DEVICE`, and no percentage appeared. Keep the
SH366101 grant, runtime service and checks of all scales and rotations open.

## B151 missing percentage, 2026-12-29

The [saved B151 ring](../docs/boards/poco-c40-gauge.md#missing-charge-on-b151-2026-12-29)
confirms that init found no device for the battery service. The B151 desktop
had no live percentage. The off-mode charge screen still has
a separate reader in the paired loader.

## A152, 2026-12-30

The [A152 ring](../docs/boards/poco-c40-gauge.md#a152-and-the-sd56-meter-candidate-2026-12-30)
confirms a missing reader after repair. Verify the separate clock
handoff and the running sample before judging the status layout.

## B154 handset, 2026-12-30 UTC

The percentage is visible on the paired desktop. Check the other
orientations and scales on the handset before closing the layout task.
See [boots 207 and 208](../docs/boards/poco-c40-gauge.md#b154-live-charge-2026-12-30-utc).
