# 100005-MOB-0044 — The POCO C40's USB host: full speed for its single-point DWC2, and one adapter swap that tries the core's settings

**Type:** firmware (`tools/jr510_uboot`) · **Owner:** `MOB` (Claude session) · **Priority:** P1 · **Status:** in progress (2026-12-13: made, built (`u-boot.bin` 187306a0…6cb6) and run in QEMU; the swap needs the maintainer's hands) · **Blocked by:** the run on the phone (the maintainer's hands for the OTG adapter) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

The first USB host run on the phone (2026-12-13 14:23 UTC, `--usbhost`, U-Boot `c2974c4a…` and MIND from DRV's 100005-DRV-0151):
- U-Boot's own DWC2 host driver and MIND's both set up the USB 2.0 hub (GL850G, 05E3:0608) at high speed.
- Every full- and low-speed device behind the hub failed: U-Boot's `USB device not accepting new address`, MIND's transaction errors on split transactions.
- The keyboard alone on the port was tried only after MIND's driver had stopped all transfers (100005-DRV-0151's progress), so low speed on the port is untested.

The core's registers explain the hub:
- GHWCFG2 reads 228FF872. Its bit 5 (SingPnt) says a single-point core, built without hub and split support.
- A high-speed hub's full- and low-speed devices need split transactions, which this core cannot make.
- With HCFG.FSLSSupp the port enumerates at full speed. The hub then runs at full speed, and its devices are reached without splits. A low-speed one needs the core's PRE packet, which a single-point core may lack too.

Other settings differ from the stock kernel's host (Linux 5.4's dwc2 with `jlq,dwc2-usb`'s parameters: no HNP/SRP, no LPM, INCR16):
- U-Boot leaves GUSBCFG's UTMI+ width at 8 bits. Linux picks 16, since GHWCFG4 (DE10BA20) offers 8 or 16 and JLQ's PHY is a `usb_phy`, not a generic PHY.
- Linux sets TOutCal to 7; U-Boot leaves 0.
- Linux sets HFIR's RldCtrl and writes its interval at each port enable; U-Boot does neither.

The PHY's set-up already matches the stock `phy-jlq-dwc2.c` (supplies, resets, eye-diagram word 0x03FF66C6, SUSPENDM_DIS, the VBUS-valid override off for the host). The charger's R05 read 8F: its watchdog bits 5:4 are 00, so the watchdog is off and cannot drop the boost.

## Plan

1. `mind.patch` for U-Boot's `drivers/usb/host/dwc2.c`:
   - a weak hook `mind_dwc2_knobs(regs, stage)`, called after the core's set-up, after the host's and after each root port reset;
   - the first 8 failed transactions after each start printed with HCINT, HCCHAR, HCSPLT and HCTSIZ.
2. `mind_usb.c`:
   - `mind_dwc2_knobs` sets what the environment asks: `mind_dwc2_w16` (16-bit UTMI+, the core reset after it, as Linux's `dwc2_hs_phy_init` does), `mind_dwc2_tout` (TOutCal), `mind_dwc2_fs` (FSLSSupp), `mind_dwc2_hfir` (RldCtrl and the interval);
   - `mind_usb chg` reads the charger's R01, R05, R08 and R09 (the boost running, its fault, the watchdog), and writes nothing;
   - `mind_usb count` counts the devices set up into `mind_usb_count`;
   - `mind_usb phy` prints the PHY's words before it writes them.
3. `mind.env`'s `mind_usbtest`, run when the volume's header says `usbhost=2` (`ramvol.py --usbtest`, `run-on-phone.sh --usbtest`):
   - part A, the keyboard alone in the adapter: variants A1-A4 (8 or 16 bits, with and without the stock kernel's TOutCal and HFIR);
   - the boost off for 30 s while the maintainer puts the hub (keyboard, mouse, dongle) in the keyboard's place;
   - part B: variants B1-B5 (high speed as before, high speed with the stock kernel's settings, full speed only with 8 or 16 bits, full speed with U-Boot's settings);
   - after each variant: `usb tree`, the count, the charger's state, the core's registers;
   - the variant of part B that set up the most devices runs again, and MIND inherits its UTMI+ width (100005-DRV-0151 keeps the width it finds, and holds a single-point core to full speed itself).

## Acceptance criteria

- [x] U-Boot builds (`u-boot.bin` SHA-256 recorded in `build.sh`).
- [x] In QEMU (`virt`, the stock tree, a volume with `usbhost=2`): `mind_usbtest` runs both parts and all nine variants. Their USB steps fail, as QEMU has no DWC2. The best variant runs again, then the loader starts. Evidence for QEMU only (MC-12.1).
- [ ] On the phone, part A: `usb tree` with the keyboard for at least one variant, or each variant's HCINT lines and the charger's state.
- [ ] On the phone, part B: `usb tree` with the hub's devices for a full-speed variant (B3-B5), and the charger's state after each.

## Related

- [100005-DRV-0151](100005-DRV-0151-a-dwc2-host-driver-in-usb-host.md): MIND's driver, which now holds a single-point core's port to full speed.
- [100005-MOB-0040](100005-MOB-0040-u-boot-marks-the-dwc2-set-up-for-the-host.md): the mark and `--swap`, the branch this is built on.
- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md): the test cycle and the USB facts from the sources.
