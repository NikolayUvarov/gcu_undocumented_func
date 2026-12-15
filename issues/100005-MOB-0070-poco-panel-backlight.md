# 100005-MOB-0070 — POCO C40 paired boot and BOE backlight

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** Hardware and KRN/DRV review · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The BOE handset ran the shell on release 14 A with the MOB-0068 bootloader. The camera and the maintainer saw a dark display. Power held at 87.877 s was followed by KEY MENU OPEN at 87.882 s. The log also recorded touch input and DSI -1. The physical cause is still unknown.

## Plan

Add an explicit paired profile with the previously exercised BOE DCS brightness transaction. Leave timing, the existing profiles and the enrolled releases alone. Expose the DSI page only after the touch prerequisites and bounded FIFO checks succeed.

## Acceptance criteria

- Reproduce the new template and the preceding paired build. Keep provisioning and diagnostic commands out.
- Test the compiled board tree and FIFO model with the radio, touch and USB present and absent. Check a corrupted node, a silent host and failure at each write boundary.
- Inspect the physical panel after reboot, verify the DSI grant, Power, touch, desktop return and USB connectivity. Record the WCN diagnostic separately. Confirm a repeat boot.

## Related

[MOB-0068](100005-MOB-0068-poco-touch-wcn.md), MOB-0043, MOB-0062, MOB-0069, DRV-0144 and the [bootloader guide](../tools/jr510_uboot/README.md).
