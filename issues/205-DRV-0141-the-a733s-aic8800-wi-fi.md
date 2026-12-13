# 205-DRV-0141 — the A733's AIC8800-family Wi-Fi over SDIO

**Type:** driver (a new Wi-Fi driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** in progress (2026-12-13, SDC1 binding and D80 function identification model) · **Blocked by:** [init resources](requests-KRN.md#a733-sdio-in-init-for-drv-0141-mob-2026-12-13), qualified hardware setup, firmware source and transport · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** D, H · **Constitution:** MC-1.5, MC-5.1, MC-11.9, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 1 (2026-12-11). Vendor SDIO IDs c8a1:0082 and c8a1:0182 sit on the SDIO host at 0x04021000, SPI 162. That host is separate from the microSD controller of 205-MOB-0025.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the SDIO transport and the exact chip and firmware protocol.
- Deliver the firmware as AGENTS.md says for proprietary files: fetched into `proprietary/`, checked by SHA-256, copied onto the disk, never committed. Record its source and licence.
- The station side is NET's `wlan`, over `wlanfm.wit` if the chip is FullMAC (as `bcm_fmac`) or `wlanhw` if not. Country policy with NET: Uzbekistan, from the owner's verified catalogue.

## Acceptance criteria

- [ ] On the board (MC-12.1): a scan; a join to the maintainer's network with the PMK kept as `wlan` keeps it; DHCP; and recovery after the access point goes away.

## Radio qualification, 2026-12-13

The saved Ubuntu boot log identified AIC8800D80, revision 0x07,
subrevision 0x82 and the U02 firmware names. The two class 07 functions
on Linux mmc2:390b were 1 (c8a1:0082, aicwf_sdio) and 2 (c8a1:0182,
aicbsp_sdio). The Linux index is assigned at runtime. The device tree
names controller SDC1, PG0 for clock, PG1 through PG5 for data and
command, PM0 for host wake and PM1 for WLAN enable. PM2 resets Bluetooth.
The two 1.8 V supplies are shared. Do not reuse the SD slot's clock or
voltage profile.

- `common/a733_sdio.rs` checks the distinct radio page, interrupt, pin
  references, CCU and both consumers of the shared rails against the
  device tree and platform table. No control register is changed.
- `aic8800/src/identify.rs` uses the existing Allwinner SDIO layer to
  read function zero after card selection, checks both function classes
  and walks each function CIS with a range and tuple limit. Only the
  ordered identity pair qualifies. This does not establish the silicon
  revision needed to choose firmware.
- The binding and discovery are for model and capture tests. No startup
  grant, radio power sequence, firmware load or association is wired in.
  Confirm the actual CIS, revision, clock and pins before enabling either
  function. Check cold boot, Bluetooth coexistence, power loss and reset
  separately. Keep the current microSD service unchanged.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
