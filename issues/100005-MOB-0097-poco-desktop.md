# 100005-MOB-0097 — Readable touch settings and pinned backgrounds

**Type:** enhancement · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** APP review · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

On the POCO C40 a pinned program obscures the live background. Switching to a level reef controlled by tilt takes several separate choices. Touch page boundaries need to agree with the drawn tabs on narrow screens.

## Plan

The maintainer assigned MOB this specific wm change on a separate branch for APP review. Expose three built-in actions in the common catalogue. Keep selection, labels, pin removal and system controls legible. Save the fade and pinned actions in wm.conf. Test the paired SD56 release separately from the integration build.

## Acceptance criteria

- The drawn tabs match hit testing on phone and monitor grids, with a touch exit and keyboard access.
- Picture offers 0, 25, 50, 75 and 100 percent tile transparency. Caption, feedback and targets survive full fade.
- A tap applies the selected background. A hold pins without applying. Saved pins can be reloaded and removed without confusing a program with a preset.
- Aquarium uses fish-eye, tilt-forward, level horizon and scene effects. Text is a single colour with clock and system data. Blobs uses the fastest speed.
- Verify the signed paired update and fallback, collect physical observations and request APP review.

## Related

[APP request](requests-APP.md) · [Bench evidence](../docs/boards/poco-c40-bench.md) · 100005-APP-0203 · 100005-APP-0214
