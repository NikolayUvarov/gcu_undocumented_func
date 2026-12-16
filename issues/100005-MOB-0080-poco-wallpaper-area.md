# 100005-MOB-0080 — Keep POCO wallpaper information above the status line

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** [APP review](requests-APP.md#poco-wallpaper-information-above-the-status-line) and a handset check · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-12.1, MC-12.3

## Problem

On the enrolled POCO C40 the bottom status line covers the date under the
wallpaper clock. The B30 desktop photograph shows the overlap. The bar follows
the inset desktop while the information uses the physical display edge.

## Plan

Use the phone's existing rotated desktop geometry for wallpaper information.
Keep the scene full screen and respect scale changes and the safe-area switch.

## Acceptance criteria

- Reproduce the original portrait overlap and check the corrected date and its
  shadow against the actual bottom row at each turn and at 100, 150 and 200%.
- Keep the existing screen selection for other machines and when insets are off.
- Check portrait and landscape on the handset with the aquarium running.

## Related

- [POCO status](100005-MOB-0076-poco-status.md)
- [Safe areas](100005-APP-0198-the-screens-safe-areas.md)
- [APP review](requests-APP.md#poco-wallpaper-information-above-the-status-line)

## Progress, 2026-12-17

Commit `16ed8d3c3` on `codex/100005-MOB-0080-poco-wallpaper-area` uses
the first inset cell rectangle, in pixels including the grid origin, on
a single-screen phone. A change of rectangle refreshes the overlay. The
aquarium still renders to the whole grid. Turning safe areas off restores
the original display selection.

Both bare-metal release builds of wm passed on LEG9. After fast-test merge
`49039cbc1`, 170 host tests passed on the working branch (9 POCO touch and
desktop, 93 wm, 5 panel turn, 4 panel grid, 59 aquarium). The regression
reproduced the old portrait date overlap at 100%. It checked the new
digital and analog clocks, date, shadow and reef cell mask in both lower
corners at four turns and three scales for radii 40 and 68. At 200% the
test uses hours and minutes so the clock fits portrait. It does not test
an oversized clock with seconds at that scale.

B30 on the phone predates this fix. APP review and an on-glass check remain.
