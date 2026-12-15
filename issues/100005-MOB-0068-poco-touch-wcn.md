# 100005-MOB-0068 — POCO C40 enrolled SD with touch and optional WCN

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** MOB-0069 and physical checks · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.12, MC-12.1, MC-12.3

## Problem

The panel profile can start the touch controller. The separate paired profile can prepare private WCN input. The owner needs both in one independent SD start and a physical recovery path.

## Plan

- Combine only the read side of the touch profile with the private WCN profile. Keep all previous profile pins. Verify the release artifacts before any radio startup. Keep enrollment and firmware installation outside the combined build.
- Use the existing pinned EFI loader and handset commitments. Keep the eMMC pair in reserved RAM, retain the two manual recovery buttons and allow SD startup when either optional input is unavailable.
- Exercise USB, local, touch and WCN handoffs on the generated tree and test missing firmware, register boundaries and recovery.

## Acceptance criteria

- Reproduce earlier pins. Test the combined tree and verify the private build has neither the file installers nor a general USB diagnostic or internal reader.
- Check the combined profile on the selected handset with the reviewed init. Verify touch, the exact radio grants and cleanup, independent A/B restart and manual recovery. Wireless association and Effector update remain separate checks.

## Related

[Paired WCN](100005-MOB-0064-poco-enrolled-wcn.md) · [Touch](100005-MOB-0066-poco-enrolled-touch.md) · [Release files](100005-MOB-0067-poco-radio-files.md) · MOB-0069
