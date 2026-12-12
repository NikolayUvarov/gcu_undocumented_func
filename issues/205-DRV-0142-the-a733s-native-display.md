# 205-DRV-0142 — the A733's native display: DE, TCON and HDMI owned by MIND

**Type:** driver (`sunxi_display` or a new display driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** open (2026-12-11) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md); [177](177-display-output.md) · **Roadmap:** G, H · **Constitution:** MC-1.5, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 2 (2026-12-11). The firmware leaves one 1920x1080 GOP scanout. `wm` runs on it, but it cannot change modes, follow hot-plug, read EDID or flip without tearing.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the DE, TCON and HDMI PHY ownership, the clocks and bounded frame memory.
- Serve the existing display interface (`display.wit`, with its flip calls of 1.6), so `wm` and the aquarium are unchanged. Reuse `sunxi_display` where the A733's blocks match the H616's (100004-DRV-0122), and say where they do not.
- Keep the console if anything fails: fall back to the firmware's scanout.

## Acceptance criteria

- [ ] On the board (MC-12.1): EDID read, a mode chosen, the picture seen by the maintainer, hot-plug followed, and flips without tearing at vblank.
- [ ] On failure the console stays.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
