# 352-KRN-0495 — Start the installer beside a working USB system

**Type:** boot and file service · **Owner:** KRN, delegated to LNK (Codex) for review · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** 352 · **Constitution:** MC-9.1, MC-9.4, MC-12.1, MC-12.3

## Problem

The PC needs to keep both working slots when an owner wants to install onto a separate disk. A normal boot cannot write a target. A raw ISO in place of the stick would destroy the working system.

## Plan

Pick a clean, pinned El Torito volume in the outer loader on the local console. Use the existing live handoff, signed boot set, RAM disk and installer. Keep the normal slot path as the default. Identify the source again in the service, even if USB storage presents a different disk first.

## Acceptance criteria

- [ ] No key takes the usual path. Choosing Live leaves a trial count, the settings and the boot records alone. The signed manifest and keys meet the stick's floors.
- [ ] Synthetic settings and agent state stay off the new disk. Refuse the source even by number and with a clone present. Test a distinct USB target.
- [ ] Keep both confirmations. A cut mid-copy leaves no ESP. Boot the USB both ways after the cut.
- [ ] KRN/UPD review and the x86 USB image, ISO, power loss and rollback checks before landing.

## Related

[352-UPD-0048](352-UPD-0048-the-installer-onto-a-disk-of-this-machine.md), [352-KRN-0473](352-KRN-0473-every-disk-reaches-the-installer.md). Assigned by KRN on 2027-01-01 in the reply to LNK about the one-stick installer.
