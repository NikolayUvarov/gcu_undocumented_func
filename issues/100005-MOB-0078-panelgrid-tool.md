# 100005-MOB-0078 — Standalone panelgrid with live controls on phones and monitors

**Type:** diagnostic application and bench integration · **Owner:** MOB (patterns and measurements), APP (application), EFF (remote control) · **Priority:** P1 · **Status:** split agreed (2026-12-17) · **Blocked by:** 100005-APP-0213, [100005-KRN-0413](100005-KRN-0413-one-screens-whole-raster-for-a-pixel-window.md), 100005-EFF-0049 · **Roadmap:** H / 100005, G · **Constitution:** MC-3.11, MC-12.1, MC-12.3, MC-12.4

## Problem

A bring-up operator needs to show one identifiable pattern on one physical
display and change it on command while looking at the panel through a
camera. The temporary wm loop in 0077 owns the desktop event loop, uses a
fixed sequence and offers no external frame synchronisation. A screenshot
cannot measure the mask over a panel. The next phone, tablet or monitor
must not require a special wm build or different hard-coded geometry.

## Plan

1. Reuse the pixel generator from 0077 in a standalone program. Query
   the output list, current mode, physical pixel dimensions, transform
   and generation. Require an explicit output for a multi-screen desk.
   Cover its full native raster, including unsafe edges, with compositor
   indicators still visible. Leave other displays and wm responsive.
2. Start locally from a console or the launcher. Provide an interactive
   session with a bounded control channel. Proposed commands are
   `list`, `start --screen ID`, `show frames`, `show grid --step 8 --offset 4`,
   `show checks --pitch 12 --phase A`, `phase B`, `hold`, `next`, `prev`,
   `play --interval-ms 8000 --passes 2`, `status` and `stop`.
   Support touch, keys, a local script over the cable and, when authorised,
   the same controls through Effector. Validate numeric ranges and reject
   stale sessions, unknown outputs, unsupported modes and arbitrary payloads.
   Version any new interface and document the transition from the wm test.
3. Include the one-pixel white perimeter, numbered insets, light and dark
   fields, offset rulers and RGB/CMY squares alternating with black.
   Freeze phase pairs at identical coordinates. Add asymmetric corner
   markers, coordinate ticks, output dimensions, orientation, frame number
   and a camera-readable pattern ID away from the edges. Never stretch a
   bitmap. Allow changing pitch, offset, phase, pattern and dwell in place.
4. Acknowledge a new frame only after it is presented, with session,
   frame ID, output generation, native geometry, pattern parameters and
   monotonic time. Distinguish a submitted frame from confirmed scanout.
   Hold it until capture/advance or a bounded timeout. Invalidate old
   acknowledgements on rotation, hotplug, loss of focus or sleep. Restore
   the desktop, keyboard and pointer even on timeout or a client crash.
5. Match the camera image to the pattern and its reference by the corner
   marks. Estimate perspective, residual lens distortion and uncertainty
   from the rulers. Sample both phases and the light field to estimate the
   visible outline, curved notch and each rounded corner independently.
   Reject cropped, blurred or ambiguous shots. Report per-edge exclusions
   and confidence with the display identity and mode. Keep photos local.
   Never apply margins automatically. Check a proposed status strip in all
   four rotations on the real screen before promoting a board profile.

## Acceptance criteria

- [ ] Start the app without rebuilding wm or rebooting. Switch or hold
  patterns from the local console while the app remains alive. Repeat
  through an approved Effector session with cable control taking priority.
- [ ] Host checks cover odd dimensions, clipping, portrait and landscape,
  100/150/200 percent text scale, complementary phases, labels, frame
  sequence, stale commands, duplicate delivery and invalid inputs.
- [ ] The display under test can change without interrupting other
  screens. Escape, touch exit, disconnect, app crash, screen-off and
  generation changes restore a usable desktop and the first tap works.
- [ ] On a POCO C40 and a second panel with a different geometry, capture
  matched phases and a light field. Compare the measured edge against
  independent ruler positions and report the residual error in native px.
  Repeat after rotating the device and after restarting the tool.
- [ ] Publish a reproducible operator guide, an example scripted capture
  and a per-output result format. Record unsupported modes explicitly.

## Related

[Bench prototype](100005-MOB-0077-panel-grid.md),
[POCO status](100005-MOB-0076-poco-status.md),
[Trusted marks](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md).

## Work split, 2026-12-17 (Moscow)

APP took the standalone application and full-raster handoff in
100005-APP-0213 with KRN review of 100005-KRN-0413. EFF reported its
bounded command path on a branch in 100005-EFF-0049. The handset's B30
still runs the temporary wm loop. The first portrait measurements in
[0077](100005-MOB-0077-panel-grid.md) use that loop. They do not exercise
the independent application or remote commands. Keep a hold and explicit
frame acknowledgement in the application. Several markers washed out on
bright frames and a partial camera frame needed to be discarded.

## Integration follow-up (2026-12-29)

The MOB branch still intercepted the exact program name in Run and at wm
startup. On 5b797186b the x86 wm suite saw the embedded pattern pages
instead of the shell lending a bench client to the standalone application.
Leave the automatic sequence only on an explicitly configured POCO trial
boot without arguments. Route interactive panelgrid requests through the
ordinary launcher, as on main. Frozen SD56 phone builds do not include the
standalone application and keep their paired diagnostic.
