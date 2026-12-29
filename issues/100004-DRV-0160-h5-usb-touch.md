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

## Progress on 2026-12-29

Five touch and 21 HID host tests passed. The [board record](../docs/boards/orangepi-zero-plus2-h5.md#expansion-hub-and-touchscreen-2026-12-29)
separates the tap, stroke and two-finger test on boot 116 with a live
driver from enumeration in the installed release on boot 117.
A USB host replacement and return to the boot image each reacquired the
digitizer and keyboard. Motion and the visible pointer against the panel
corners still need a display. Unplug while pressed is host-tested only.

The release driver delivered a press and release on direct OHCI 1 after
the hub was removed, then identified the panel again on boot 118
([record](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#direct-input-and-a-one-boot-twi0-on-2026-12-29)).
The screen input host model reaches all four corner pixels at 1024×600.

## Direct unplug with a movement counter, 2026-12-29

The [boot 118 test](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#direct-glass-disconnect-during-boot-118)
confirmed hot re-enumeration. There was no interrupt report to decode.
Physical movement and the release of a held contact remain open.
Seven touchscreen host cases now pass, including the coordinate-change
count and panel corners. On `cdca942d3`, before the counter, the four-CPU
QEMU USB, EHCI and OHCI suites passed on acc-1 (AArch64) and acc-2
(x86-64). The x86-64 run also passed the tablet suite. These suites do
not emulate this glass. The final local run included 245 passing host
cases across 26 suites on `7c4beb401`.
