# 205-DRV-0141 — the A733's AIC8800-family Wi-Fi over SDIO

**Type:** driver (a new Wi-Fi driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** open (2026-12-11) · **Blocked by:** an SDIO host on the A733; 205-DRV-0140 first · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** D, H · **Constitution:** MC-1.5, MC-5.1, MC-11.9, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 1 (2026-12-11). Vendor SDIO IDs c8a1:0082 and c8a1:0182 sit on the SDIO host at 0x04021000, SPI 162. That host is separate from the microSD controller of 205-MOB-0025.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the SDIO transport and the exact chip and firmware protocol.
- Deliver the firmware as AGENTS.md says for proprietary files: fetched into `proprietary/`, checked by SHA-256, copied onto the disk, never committed. Record its source and licence.
- The station side is NET's `wlan`, over `wlanfm.wit` if the chip is FullMAC (as `bcm_fmac`) or `wlanhw` if not. Country policy with NET: Uzbekistan, from the owner's verified catalogue.

## Acceptance criteria

- [ ] On the board (MC-12.1): a scan; a join to the maintainer's network with the PMK kept as `wlan` keeps it; DHCP; and recovery after the access point goes away.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
