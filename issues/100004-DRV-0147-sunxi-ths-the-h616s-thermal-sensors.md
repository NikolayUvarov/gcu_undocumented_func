# 100004-DRV-0147 — `sunxi_ths`: the Allwinner H616's thermal sensors on the Orange Pi Zero 3

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-13: the driver and its host test made; init's part asked of KRN) · **Blocked by:** KRN's part numbered 100004-KRN-0371 and delegated to MOB with conditions (the page refused if the GPADC or LRADC is enabled; the SID's two words read after 100004-KRN-0367's pure read; bit 16 of the system control shown not the display's or the video engine's); blocked by 100004-KRN-0367 · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-3.1, MC-6.4, MC-12.1, MC-12.3

## Problem

The Zero 3 has four on-die temperature sensors (THS, `allwinner,sun50i-h616-ths` at 0x05070400): the GPU's, the video engine's, the CPUs' and the DRAM controller's, in the order the board's tree gives its thermal zones. MIND Core reads none of them, so a board that overheats (a closed case, the CPUs at 1.5 GHz later, 100004-MOB-0032) says nothing. The H5's THS is a different block (the H3 family's) and is not covered here.

## Plan

1. **The driver** `sunxi_ths` (made): the registers, sampling and conversion of Linux v6.12's `sun8i_thermal.c` for the H6 family with the H616's constants (offset 263655, scale 810: m°C = 263655 − count × 81).
   - The setup: CTRL0 `479 << 16 | 47` (20 µs acquisition at 24 MHz), the filter on with an average of 4, a sample each 0.25 s, the four sensors enabled; each value read back, and a block whose registers all read zero is called gated.
   - The factory calibration: the SID's eight bytes at 0x03006214 (the tree's cell at 0x14 past the SID's 0x200), passed by init as `sid=`; the computation of Linux's `sun50i_h6_ths_calibrate`, sensor 3's count from three high nibbles, a value outside 12 bits left uncalibrated.
   - The log: a first sample uncalibrated, the calibration written, then a line a minute and at once when a sensor moved by 5 °C; a line when any sensor reaches 90 °C (the tree's CPU zone is hot there) and when it falls below again.
   - Not made: a service that gives the temperatures to other programs (sysmon, a future governor), interrupts, the trip points' actions.
2. **`init`'s part, KRN's** (asked):
   - the boot list (a handoff with `sunxi_ths`);
   - the THS's bus gate and reset, CCU THS_BGR_REG +0x9FC bits 0 and 16;
   - the H616's system-control bit Linux clears before the THS reads true (`allwinner,sram` = the syscon at 0x03000000, register +0x0 bit 16);
   - the THS's page (0x05070000, with the disabled GPADC and LRADC) lent in SLOT_DEV0, `offset=0x400`;
   - the SID's eight bytes at +0x214 read and passed as `sid=` (16 hex digits in memory order), so the driver is not lent the SID (it holds the chip's serial).
3. **The board run:** the four temperatures, plausible at idle and rising under load (the shell's busy loop on four CPUs).

## Acceptance criteria

- [x] Host test `tests/sunxi_ths_host.rs` against a model: the setup in order and read back, a gated block, a register that does not take its value, the conversion, the calibration per sensor (sensor 3's split count, out of range left), the calibration words' halves, the status bits, `sid=`, the Zero 3's tree naming the node (9 tests, 2026-12-13).
- [x] The driver builds for aarch64 (`02_build.sh`'s list).
- [ ] KRN's part in `main`.
- [ ] **On the Zero 3:** the driver's lines with four temperatures between 20 and 90 °C at idle, the CPU's rising under load; the build named (MC-12.1). Not claimed until seen. The readings are the controller's as Linux converts them, not checked against a thermometer.
- [ ] The Zero 3's profile names the sensors and what was seen.

## Related

- [100004-MOB-0032](100004-MOB-0032-the-zero-3s-cpu-clock.md): a faster CPU clock wants the temperature first.
- [100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md): the buses session's PMIC.
