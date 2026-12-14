# 100005-MOB-0048 — Effector on the POCO C40, from a Live heartbeat to an acknowledged signed trial

**Type:** tooling, device integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** 100005-MOB-0041 and 100005-MOB-0045, [KRN handoff](requests-KRN.md#poco-c40-modem-ram-and-wi-fi-handoff-mob-2026-12-14), [NET station](requests-NET.md#poco-c40-wcn3990-station-boundary-mob-2026-12-14), [UPD trial](requests-UPD.md#poco-c40-trial-accounting-on-microsd-mob-2026-12-15) · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-6.5, MC-12.1, MC-12.3

## Problem

A JR510 RAM volume starts without a dedicated Effector profile. A phone visible in fastboot or a modem reporting WMI READY says nothing about the MIND agent, HTTPS, update eligibility or rollback. A Live boot loses both agent state and any writes at reset.

## Plan

1. Prepare a repeatable Live test volume from a clean build and a server configuration supplied separately. Start the agent and gateway in maintenance with a single pinned endpoint and a narrow policy. Keep the reboot timer.
2. Exercise the agent without phone firmware in AArch64 QEMU. Record phone hardware observations separately.
3. After the WCN station and signed boot trials work, test a persistent installation with its own identity. Check for releases automatically. Require local confirmation for download and installation, then verify the accepted heartbeat, rollback and retained version.

## Acceptance criteria

- [ ] Build the Live volume without importing a donor identity, journal, token or firmware. Verify both the emitted policy and the effective network grant.
- [ ] Show the startup of the two MIND services and their state location under QEMU.
- [ ] On this POCO, verify association, addressing, pinned HTTPS registration, accepted heartbeat, log collection, and update check.
- [ ] On persistent storage only, verify a confirmed signed trial and a failed trial returning to the previous version. A Live boot must not claim activation.

## Related

- [Phone cycle](100005-MOB-0029-poco-c40-test-cycle.md), [USB logs](100005-MOB-0031-poco-c40-log-over-usb.md), [agent policy](../docs/effector/policy.md), [volatile service state](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done).
