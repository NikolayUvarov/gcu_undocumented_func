# 100005-MOB-0101 — First-open program list and touch keys on the POCO C40

**Type:** integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** APP review for landing · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The maintainer requested the web preview's menu and keyboard on the physical
phone. SD56 suspends program inspection while Programs is open. The first
tap can therefore leave the user looking at a placeholder indefinitely.

## Plan

Use the actual slot's program inventory for menu hints, keep loader checks
on launch, share geometry between touch and drawing, and retain the
confirmed A155 fallback. Test the mainline and handset branches separately.

## Acceptance criteria

- [x] Test all four layers in both orientations, including cancellation,
  arrows, Esc, Tab, hold, resizing and hiding.
- [ ] Verify the input catalogue against the delivered slot and observe the
  first program list on the phone. No change to launch authority.
- [x] Confirm the new slot through Effector and check readback of A155.
- [ ] Check first open and typing on glass. Request APP review before landing.

## Related

[Phone preview](100005-MOB-0100-phone-release.md), [card recovery](100005-MOB-0079-poco-card-recovery.md),
[APP review](requests-APP.md).

## Fixed-image build

After staging the phone's ARM64 programs, set `MIND_WM_CATALOGUE` for the
wm build to the output of `python3 tools/jr510_uboot/wm_catalogue.py VOLUME`.
Replace wm in the staging area and require the same output before signing.
Omit the variable for mutable images. No hints grant rights or start a service.

## Progress, 2026-12-31

[Build and handset checks](../docs/boards/poco-c40-touch.md). The 77
candidate names were checked against the actual volume, and the first
menu was rendered on the host. Effector confirmed B156 with fallback
A155 and readback passed. The external camera showed the desktop.
First tap and typing on the glass are pending. Review requested from
APP on internal-dev-messages at 36c0686bee. Only the general UI and
catalogue are proposed for review, not the paired release branch.
