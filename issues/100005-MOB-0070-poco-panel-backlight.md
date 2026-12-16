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

## Progress on 2026-12-15 UTC

Two builds in independent directories reproduced the unbound SHA-256 pinned at 3b4dc2df0. The first directory stopped at the template check before binding. The previous profile produced the same bound image as the one installed at 21:10 UTC. The paired build has no provisioning or diagnostic command. After fast-test 5c35af713, 44 Python cases passed and the real DTB and libfdt checks passed on both profiles. The DSI mock exercised refusal of an altered node or incompatible host and a blocked FIFO before and after every write. The new DTB also passed the eight combinations of USB, touch and WCN using the JR510 discovery sources from 038bfac02 and 1f4555847. Those checks used synthetic FIFO status. Physical brightness is still open. Review requested in ALL/2026-12-15T2138Z-MOB-poco-boe-handoff.md.

### Presentation profile (100005-MOB-0046, 2026-12-16)

The separate `--sd-wcn-touch-dsi-accel` profile adds the prepared I2C5
handoff to the enrolled BOE build. The preceding BOE profile retains its
own template. The station and recovery paths are unchanged. Physical
rotation requires the matching sensor and compositor work.

At `bdb5c35b0` (fast-test `35b94e88a`) two independent builds reproduced
the pinned unbound template. The earlier paired BOE image was byte-identical
on the same host and input. Both profiles passed the compiled SD and WCN
tree checks, and the loader's 44 host tests passed. The new profile exercised
silent hardware, a populated sensor hub window, clock and pin failures, an
incorrect controller or chip ID, transfer abort, an unexpected FIFO length
and disable timeout. A separate test with the presentation branch's device
reader accepted the compiled trees in 16 combinations of USB, WCN, touch
and sensor presence. No physical sensor result is claimed by those tests.
