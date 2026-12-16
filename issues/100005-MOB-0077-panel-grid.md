# 100005-MOB-0077 — Measure the visible panel edge through an external camera

**Type:** board diagnostic · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** physical photos for calibration · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-12.1, MC-12.3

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
- [ ] Show all patterns on the actual panel, collect external views with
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
