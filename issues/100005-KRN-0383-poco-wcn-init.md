# 100005-KRN-0383 — Start the POCO C40 WCN service on a verified Live boot

**Type:** integration · **Owner:** KRN (maintainer delegated to MOB for review) · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** KRN review before landing · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.12, MC-12.1, MC-12.3, MC-12.4

## Problem

The USB bench can start the modem and receive passive beacons using the JR510 driver's Rust protocol code. The Live OS has no such service in its boot list. The modem requires its own pair of storage snapshots and verified DSP and board files. None may enter the image, logs or another service's file scope.

## Plan

Add one polled boot service before the shell in handoff 53. Match the exact board, verified modem marker, six register windows and one reserved input region. Consume the private USB input once. Give only read-only memory objects and separate DMA windows, with guards around the storage transfer. Stop on failure and require a hardware reset for another session.

## Acceptance criteria

- [x] Give nothing to a missing, wrong or ambiguous device. No fallback to a generic MMIO grant.
- [x] Build both architectures, refuse mismatched handoffs, and exercise service order, board binding and the absence path.
- [x] On the POCO C40 reach WMI READY and a passive survey in the MIND user service, retain MIND Link and return to fastboot.
- [x] Send the branch, results and outstanding limitations to KRN for review.

## Related

- [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md)
- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md)
- [Request for KRN](requests-KRN.md#poco-c40-jr510-wcn_wifi-boot-image-mmiodma-regions-and-irqs-in-init-mob-2026-12-13)


## Progress on 2026-12-15

Two USB Live boots of 0f875c64d on the POCO C40 ran the MIND user service. In both, nine RPM votes succeeded, GLINK opened, WLFW reached mission mode, and WMI READY matched the DMS identity. At 9.338 s and 9.332 s the driver reported 14 and 12 BSS respectively. MIND Link returned live logs at 480 Mbit/s before and after the survey. Each timed return reached stock fastboot. The retained log on this branch contained only U-Boot. Effector was enabled and reported NoNetwork. No association, IP, update or persistence claim.

The first two runs used a temporary handoff number 49. This also identifies a different 62-image layout in the unred branch. Do not mix them. Reserve 53 for this branch, distinct from 49–51 in the other tracks and 52 in the fast-test combination. Replace the loader and kernel together. The kernel checks the number before accepting the image list.

## Review evidence on 2026-12-15

The matching 53 loader and kernel at 4c2c55f466f0db39d6d82232b1bd893cc78fbc02 reached WMI READY at 8.028 s and completed one passive survey at 9.333 s with 11 BSS. MIND Link returned logs before and after the scan. Stock fastboot returned on the timer. The agent was on and reported NoNetwork. No network update on this handset.

The same code revision built for both targets. The host suites for the boot ABI, service order, device binding, Qualcomm IPC and WCN passed (127 tests), as did the AArch64 U-Boot check. On this branch all 52 requested x86 and AArch64 groups passed through Effector on x32, acc1, acc2, rz and i9. The 63 successful executions include repeated builds on different machines. They cover single-CPU tests, networking, updates and rollback in the respective emulated configurations. The branch results do not cover the combined test image or a landing candidate. Sent to KRN for review in c2bb84aaf. The issue stays open pending KRN review.

## POCO comparison trial (2026-12-17)

For MOB-0057, only the separately compiled, enrolled USB trial B44 may receive the existing read-only updater badge, to check the version and disk confirmation before the two owner-authorised measurements. No new ABI, update operation or station endpoint. KRN notified in 82ea4daf6, review pending.
