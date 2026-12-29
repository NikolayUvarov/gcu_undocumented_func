# 100004-DRV-0160 — A primary pointer for the USB glass on the H5

**Type:** driver · **Owner:** DRV (MOB bench) · **Priority:** P1 · **Status:** in progress (2026-12-29) · **Blocked by:** — · **Roadmap:** H / 100004 · **Constitution:** MC-12.1, MC-12.3

## Problem

On the Orange Pi Zero Plus 2 the USB adapter of the 7-inch glass sends ten
contact slots in one report. The generic tablet layout overwrites X and Y
for each finger and misses the Tip Switch. The first touch cannot click.

## Plan

Recognise the observed digitizer format on its own interface, keep one
contact by identifier across slot changes, and release it at its last
position when lifted or disconnected. Keep the keyboard interface separate.

## Acceptance criteria

- Host tests cover selection, scaling, movement, release, malformed input,
  a second finger and disconnect. Mouse, tablet and keyboard checks still pass.
- On H5, a single finger through the expansion hub gives a press, motion
  and release. No stuck press after lift or hub removal.
- Check the displayed pointer against the corners on a connected panel.

## Related

[100004-MOB-0019](100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md),
[100004-DRV-0149](100004-DRV-0149-usb-hubs-on-the-allwinner-ehci-and-ohci.md).
