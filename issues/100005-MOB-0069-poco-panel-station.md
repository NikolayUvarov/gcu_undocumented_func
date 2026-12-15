# 100005-MOB-0069 — Keep POCO C40 touch input during the station trial

**Type:** integration · **Owner:** MOB (delegated KRN blocker for review) · **Priority:** P1 · **Status:** in progress · **Blocked by:** 100005-MOB-0068 for radio handoff, 100005-MOB-0057 for transmission and KRN review · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

The verified SD touch release and the passive Live WCN release have different image tables. Substituting either loader alone could leave a handset without input or a usable trial slot.

## Plan

Share a single loader, kernel and init profile. Check the signed slot before transfer. Keep the touch and radio device tree predicates independent and retain USB recovery.

## Acceptance criteria

- Check the exact service order, both drivers and station opt-in on a clean signed build. Reject a mixed release.
- Exercise combined discovery and service order with radio authorization present and missing.
- On an enrolled phone record input, USB fallback and the radio outcome on the same boot. Record a Wi-Fi success only after a confirmed server contact over that interface.

## Related

[Touch](100005-MOB-0043-poco-c40-wm-at-start-and-touch.md), [station service](100005-MOB-0065-poco-station-service.md), [WCN init](100005-KRN-0383-poco-wcn-init.md), [independent boot](../issues-done/100005-MOB-0063-poco-independent-boot.done).
