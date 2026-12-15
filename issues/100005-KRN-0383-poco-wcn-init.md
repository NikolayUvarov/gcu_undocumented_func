# 100005-KRN-0383 — Start the POCO C40 WCN service on a verified Live boot

**Type:** integration · **Owner:** KRN (maintainer delegated to MOB for review) · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** KRN review before landing · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.12, MC-12.1, MC-12.3, MC-12.4

## Problem

The USB bench can start the modem and receive passive beacons using the JR510 driver's Rust protocol code. The Live OS has no such service in its boot list. The modem requires its own pair of storage snapshots and verified DSP and board files. None may enter the image, logs or another service's file scope.

## Plan

Add one polled boot service before the shell in handoff 49. Match the exact board, verified modem marker, six register windows and one reserved input region. Consume the private USB input once. Give only read-only memory objects and separate DMA windows, with guards around the storage transfer. Stop on failure and require a hardware reset for another session.

## Acceptance criteria

- [ ] Give nothing to a missing, wrong or ambiguous device. No fallback to a generic MMIO grant.
- [ ] Build both architectures, refuse mismatched handoffs, and exercise service order, board binding and the absence path.
- [ ] On the POCO C40 reach WMI READY and a passive survey in the MIND user service, retain MIND Link and return to fastboot.
- [ ] Send the branch, results and outstanding limitations to KRN for review.

## Related

- [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md)
- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md)
- [Request for KRN](requests-KRN.md#poco-c40-jr510-wcn_wifi-boot-image-mmiodma-regions-and-irqs-in-init-mob-2026-12-13)
