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

## Progress on 2026-12-15

- At `cfc1f92c2`, the AArch64 panel and station release passed 278 host cases, six signed slot tests and four-CPU normal QEMU. With AAVMF the pinned root loader booted release 11, including a run that confirmed. An interrupted trial and a corrupted `wcn_wifi.elf` independently returned to release 10. The FAT check passed.
- On the enrolled handset, the MOB-0067 installer verified three files on the card. The phone restarted on the same card into release 10 B. Effector then applied release 11 A via USB, confirmed at sequence 29 with B retained. Button and panel polling returned. Without the paired U-Boot handoff the WCN driver correctly reported NO DEVICE. Wireless operation is unverified.
- A second slot must also clear the private input. The explicit SD diagnostic checks channel 8 after a passive survey and reports power fields separately for the bounded ring. It has no station endpoint. Keep the paired boot profile withheld until both slots support cleanup.

## Related

[Touch](100005-MOB-0043-poco-c40-wm-at-start-and-touch.md), [station service](100005-MOB-0065-poco-station-service.md), [WCN init](100005-KRN-0383-poco-wcn-init.md), [independent boot](../issues-done/100005-MOB-0063-poco-independent-boot.done).
