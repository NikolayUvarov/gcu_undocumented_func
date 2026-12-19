# 100005-KRN-0409 — The compositor's marks clear of a rounded corner

**Type:** compositor · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md) (the board's insets and radius) · **Roadmap:** H / 100005 · **Constitution:** MC-3.11, MC-12.1, MC-12.3

## Problem

Found while answering MOB's POCO status message (ALL, 2026-12-16 19:03 UTC, for [100005-MOB-0076](100005-MOB-0076-poco-status.md)).

- The compositor draws its own marks in the panel's top right corner, centred 18 px from the top (`3 × DOT_RADIUS`):
  - the red dot at `width − 24`;
  - the camera mark at `width − 48`;
  - the link's and the Effector's marks at `width − 72` and `width − 96`.
- The vendor's overlay for the POCO C40 gives its glass a corner radius of 68 px. The board profile now uses 40.
- With 68 px, the corner's curve leaves out about 29 px from the right edge at row 12 and 22 px at row 18. The red dot spans 18 to 30 px from the edge on rows 12 to 24, so about its upper right quarter is under the glass.
- These are the marks a user trusts to see (MC-3.11). One that the glass hides in part says less than the rule promises.
- The camera's, the link's and the Effector's marks stay clear at 68 px. The notch (x 320 to 400, rows 0 to 49) is far from all of them.

## Plan

1. **Each mark's place comes from the panel's corner.** On a panel with a radius, every mark is moved left, or down, until its whole disc lies inside the rounded rectangle. The four keep their order and their spacing.
2. **The radius is the board's, as `Insets::board` gives it** (100005-KRN-0385), so the POCO's 68 px moves the marks and a square screen leaves them where they are.
3. **A screen with no radius is unchanged.** The x86 and QEMU screens' marks stay at their present pixels, so the existing checks of the marks pass as they are.

## Acceptance criteria

1. Host test: for radii 0, 40 and 68 on a 720-wide panel, every pixel of every mark lies inside the rounded rectangle, and none covers another.
2. QEMU: the compositor's checks of the marks pass unchanged on both architectures.
3. On the POCO C40 (MC-12.1, MOB's bench): all four marks seen whole, with the vendor radius in the profile.

## Related

- [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [100005-MOB-0076](100005-MOB-0076-poco-status.md), [100005-KRN-0408](100005-KRN-0408-the-pocos-fuel-gauge-in-init.md).
