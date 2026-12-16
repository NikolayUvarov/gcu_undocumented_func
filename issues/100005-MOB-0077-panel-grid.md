# 100005-MOB-0077 — Measure the visible panel edge through an external camera

**Type:** board diagnostic · **Owner:** MOB · **Priority:** P1 · **Status:** measured in portrait (2026-12-17) · **Blocked by:** revised placement and rotation checks · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-12.1, MC-12.3

## Problem

On the POCO C40 the vendor resource reserves a rectangle around a curved
cutout. A screenshot includes covered pixels. It cannot tell where paint
disappears under the glass or where the corner arcs start.

## Plan

1. Give a single screen a temporary native-pixel test display, independent
   of the text scale and the safe area. Use the full surface on other
   phones too. Keep the compositor marks visible and leave settings alone.
2. Show a one-pixel white border, numbered nested frames and calibration
   grids. Use known positions around the whole screen to check perspective.
3. Photograph the physical edges, compare with the generated reference,
   and record the bounds and uncertainty before moving status text up.

## Acceptance criteria

- [x] Verify border continuity, pixel pitches, bounds, exit and return to
  the desktop on the host, including small, landscape and odd-size screens.
- [x] Show all patterns on the actual panel, collect external views with
  the corners and top edge in frame and restore the running desktop.
- [ ] Distinguish camera cropping, glare and compositor marks from cutouts.
  Report measured visible limits and check the revised positions on glass.

## Related

[POCO status](100005-MOB-0076-poco-status.md),
[POCO desktop](100005-MOB-0071-poco-screen-sleep-and-touch.md).

## Bench progress, 2026-12-16

On `codex/100005-MOB-0077-panel-grid` at `3681d7088` (fast-test merge
`34916183c`), `panelgrid` in Run shows ten pages. In addition to the
frames, grids and pale field, each of the 24, 12 and 6 px checkerboards
has a second exposure swapping black and RGB/CMY. Compare matched
positions across the pair, using the four square markers and the rulers.
The one-pixel border stays white. The marker, labels and compositor marks
are excluded from colour measurements. See `docs/phones/panel-grid.md`
on the branch.

The AArch64 and x86-64 wm builds completed. The host suites on the MOB
branch passed (4 grid, 7 POCO touch, 91 wm, 5 panel). They cover the
page and exit state machine, bounds and native pixel patterns. AAVMF
started the signed bench release 29 on trial, then returned to 28 on
missing confirmation and separately rejected a modified file in the trial
slot. The test image passed fsck. These checks do not measure glass,
display handoff or the actual repaint after leaving the probe.

## POCO bench follow-up, 2026-12-16

- APP's review identified a missed release on Run. The combined branch
  `codex/100005-MOB-0077-poco-keys` at `f100bab14` finishes that press,
  documents the desktop pause and integrates APP-0212's on-screen arrows
  and the 0076 retry. AArch64 and x86-64 wm built. After fast-test merge
  `950ff6461` the MOB branch passed 4 grid, 8 POCO, 93 wm and 5 panel
  host tests. The four reference markers were detected at the expected
  coordinates in all ten 720 by 1650 renders.
- The signed bench package is now 30. AAVMF started slot B on trial and
  returned to 28 on no confirmation and separately on a changed trial
  executable. The test FAT passed fsck. On the phone the USB loader
  matched confirmed A (28), fallback B (27), the paired loader and the
  card identity before staging. It read back the changed files and all
  166 release entries, publishing the timestamp last. The paired loader
  was restored. This only records delivery to the update source.
- The desk returned but the new trial and physical grids have yet to be
  observed. Effector came online, then refused both log requests with
  `journal`. See the [EFF follow-up](requests-EFF.md#poco-operation-journal-after-cable-staging).
  Keep the previous margins. No physical calibration claim follows from
  the host references or a cropped camera image.
- The separate application and command loop are tracked in
  [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md).

## Physical panel, 2026-12-17 (Moscow)

On the enrolled 720 × 1650 POCO C40, `f100bab14` (bench branch,
fast-test merge `950ff6461`, pending integration), signed release 30
started from B on trial and confirmed on disk at sequence 68, fallback A28.
See [the card repair](100005-MOB-0079-poco-card-recovery.md). The external
1920 × 1080 camera captured all ten pages, including the four corners.
Two Effector log collections over USB completed. After the automatic
sequence the desktop returned. Later photographs show the aquarium,
clock and CPU changing. The local test can be repeated with `panelgrid`
in Run. No fastboot session is required on that build.

- The handset stayed in portrait. Match the four markers 80 px inward
  from the outermost pixels. Use the fixed camera pose from clear frames
  for overexposed ones. Correct the local perspective residual at each end
  with the corners of the 24 px pair. The 90th percentile fit residuals
  were 1.22 px at the camera end and 0.60 px at the other end. These are
  in-sample residuals. Some individual shots had glare or a partial frame.
- Compare the two light fields and brighter channel across each pair.
  Near the cutout, at native rows 48–95, the 24, 12 and 6 px pairs
  switched bright and black at all 18, 76 and 284 sampled contrasting
  cell centres respectively. Exclude text, the compositor dot, markers
  and the overexposed panel centre from this comparison.
- With (0,0) at top left, the following are approximate first lit rows.
  Allow several pixels for exposure, interpolation and lens error.
  At x=360 the two light fields gave 43.5 px, the 24 px pairs 43.5 px,
  the 12 px pair 46.5 px and the 6 px pair 44.5 px.

| Distance from x=360 (px) | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| First lit row, light fields, rounded | 44 | 43 | 39 | 31–32 | 19–20 | 8–9 | 3 | 0 |

The curved shoulders extend past the vendor's central 80 px rectangle
near row zero. Circular fits to the light field gave roughly 64 and 66 px
at the top and 62 and 61 px at the bottom. Keep the 68 px corner guard.
The current labels fit in portrait. Before raising them, allow clearance
for the curved shoulders at each glyph, the trusted marks and each text
scale. Verify the next placement in all turns before changing the profile.
The physical photos stay on the bench.
