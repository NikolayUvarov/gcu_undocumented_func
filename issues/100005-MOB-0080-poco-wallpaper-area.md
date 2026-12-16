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
