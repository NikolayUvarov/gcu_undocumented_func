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

## Identification checks on the host, 2026-12-13

Branch `codex/205-DRV-0141-a733-sdio` at `c8c3949fe` passed 7 AIC,
4 A733 binding, 27 sunxi_mmc and 20 sunxi_sdio host tests. Both
saved device trees passed the binding check. Submitted for landing at
20:26 UTC. Neither a native scan nor a connection has been observed.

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

## Discovery before firmware load, 2026-12-13

After trial 14, the SD Ubuntu on this board reported SDC1 on PG0–PG5.
The first attempt at 400 kHz timed out on CMD52 and CMD5. The next
power-up around 7.10 s reached RCA 0x390b. The two functions matched
the IDs above. Sysfs showed OCR 0x00300000. The host reported no vmmc
or vqmmc consumer and a manually set OCR. Its ios display of 3.30 V
does not measure the radio supplies. Both rfkill regulators reported
enabled at 1800000 uV. Never infer the rail settings from OCR.
The Bluetooth controller appeared under UART1 (ttyS1). No reset was
requested. The later 400 MHz module and 200 MHz four-line SDR104
settings in Linux followed tuning. They are not startup values.

`aic8800/src/discover.rs` joins the existing polled controller and SDIO
selection to the D80 identification code. It requires init to qualify the
separate page, pins, both rails, reset ownership and effective card clock.
The first model assumes the v5p3x revision used in the board SD profile.
Check SDC1 separately on the board before using this assumption. The
probe refuses an active host and an unrepresentable divider. It keeps
one line and identification speed for both CIS reads. Selection includes
the common SDIO reset. No rail operation, function enable, CMD53,
firmware, boot-image change or association is part of this model.

The input rate is the effective card rate with CLKCR divider zero,
after any SDR prescaling. The v5p3x SD model divides that by `d + 1`.
The shared SDIO model divides by `2d` for positive dividers. With a
12 MHz input, the previous divider 15 gave 750 kHz in the first model.
Use 29 to stay within 400 kHz under both models. The eight-bit field
now limits the input to 102.4 MHz. Refuse higher rates before any
controller access. Confirm the SDC1 rate and divider on the board
before connecting this code to init.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
