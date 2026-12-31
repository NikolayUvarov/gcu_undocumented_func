# 100004-MOB-0007 — The AXP313a PMIC on the Orange Pi Zero 3, with an interface ready for the AXP803

**Type:** driver (the phone's own chip) · **Owner:** `MOB` · **Priority:** P3 · **Status:** in progress (2026-12-13: `axp_pmic`, read only, host tests) · **Blocked by:** [100004-MOB-0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done), [100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md) (the TWI driver, for R_I2C) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md); [100000](100000-a-phone-the-pinephone-first.md), stage 2 (the AXP803); [100002](100002-power-on-a-battery-idle-frequency-and-sleep.md) · **Constitution:** MC-2.3, MC-6.3, MC-12.1, MC-12.3

## Problem

**The PinePhone's AXP803**, on RSB, gives:
- the power key, the battery and its charging;
- the regulators for the display, the modem and the cameras.

**The Orange Pi Zero 3's AXP313a** is a much smaller chip, on I2C (R_I2C, 0x07081400): three DCDC outputs and an LDO. It is enough to shape the interface and the safety rules before the phone.

**A PMIC can damage the board.** A wrong voltage on the DRAM's or the CPU's rail does it, so the driver changes only what its policy allows.

## Plan

1. **The interface,** `idl/pmic.wit` 1.0:
   - **calls:** the rails and their state; a rail set within the limits the board's tree gives (`regulator-min-microvolt`, `regulator-max-microvolt`); the power key's events and the battery later;
   - **one interface, several chips:** the AXP313a first, the AXP803 with the phone.
2. **The AXP313a's driver:**
   - it reads the chip's ID and the rails' state;
   - the CPU's and the DRAM's rails are read-only, unless the maintainer allows otherwise;
   - writes are refused outside the tree's limits.
3. **Host tests** against a register model: limits, refusals, the ID check.

## Acceptance criteria

- **On the H618:** the rails read and match what U-Boot set (its log, or a voltmeter).
- **A rail outside its limits** is refused, and nothing is written.
- **What is not tested** is listed. The AXP803 is not covered until the phone (MC-12.1).

## Related

[100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md), [100002](100002-power-on-a-battery-idle-frequency-and-sleep.md).

## Progress (2026-12-13): `axp_pmic`, read only, on `sunxi_i2c`; host tests only

On `claude/100004-MOB-0006-sunxi-i2c`, after the bus service (100004-MOB-0006):

- **`axp_pmic/`:** the AXP313A's driver, a client of `sunxi_i2c`.
  - Its badge (`common/sunxi_i2c_clients.rs`, badge 1) allows 0x36 on the Zero 3's R_I2C with a `read` access. So the bus itself refuses any write to the chip.
  - **At start** it reads three things and logs them:
    - the version register 0x03, under U-Boot's mask 0xCF: 0x4B is the AXP313A;
    - the output control 0x10;
    - the five rails' selectors 0x13–0x17.
  - **The voltages** follow Linux's `axp20x-regulator.c` ranges for DCDC1–3, ALDO1 and DLDO1.
  - **It serves `pmic.wit`,** reads of 0x00–0x2F only, to badge 1. init mints none yet. A write is always refused.
- **`idl/pmic.wit` 1.1:** the same wire, with the text naming an I2C chip's address as a slave.
- **`tests/axp_pmic_host.rs`:** 4 tests.
  - The Zero 3 tree's rails decode as expected: DCDC1 0.92 V, DCDC2 and DCDC3 1.1 V, ALDO1 1.8 V, DLDO1 3.3 V.
  - Each range's edges are checked.
  - The driver's three reads are each one register byte then a read, the shape its badge allows.

**What this does not do yet:**
- set a rail, within the tree's limits or otherwise;
- the power key and IRQs;
- the AXP803.

The CPU's rail (DCDC2) is to be coordinated with 100004-MOB-0032, the Zero 3's CPU clock. init's grants are [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md). No board run yet (MC-12.1).

## Progress (2026-12-13): read on the board

- On the Zero 3, release `202612130721` ([evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md)), `axp_pmic` read version 0x4B (AXP313A) and outputs 0x1F.
- The rails: DCDC1 0.90 V, DCDC2 1.00 V, DCDC3 1.10 V, ALDO1 1.80 V and DLDO1 3.30 V, all on.
- Each lies within the tree's limits. They are the chip's registers decoded, not a voltmeter's reading.
- **Left:**
  - a rail set within limits, with the CPU's rail coordinated with 100004-MOB-0032;
  - a refused rail shown;
  - the power key.
