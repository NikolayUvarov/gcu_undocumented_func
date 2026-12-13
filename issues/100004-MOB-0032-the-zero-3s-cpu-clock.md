# 100004-MOB-0032 — The Orange Pi Zero 3's CPU clock: read and logged; raised only with its rail

**Type:** porting (a board) · **Owner:** `MOB` · **Priority:** P2 · **Status:** open (2026-12-13: the plan; the read asked of KRN) · **Blocked by:** KRN's read of PLL_CPUX (the request of 2026-12-13); for any change, 100004-MOB-0007's PMIC reads (the buses session) and [100004-DRV-0147](100004-DRV-0147-sunxi-ths-the-h616s-thermal-sensors.md) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-6.4, MC-12.1, MC-12.3

## Problem

MIND Core runs the H618's four Cortex-A53 at whatever U-Boot left in PLL_CPUX, and nothing says what that is. U-Boot v2026.10's SPL for the H616 sets `CONFIG_SYS_CLK_FREQ` (1008 MHz on this family unless the defconfig says otherwise), and the AXP313a's DCDC2 (`vdd-cpu`, 0.81–1.1 V in the tree) at the voltage its SPL chose. The tree's OPP table goes up to 1.512 GHz at speed-grade-dependent voltages (the SID's `cpu-speed-grade` at +0x0, 2 bytes). Raising the clock without first raising DCDC2 crashes the board; lowering it saves power.

## Plan

1. **Read** (asked of KRN): at boot, init reads the CCU's PLL_CPUX_CTRL_REG (+0x000: enable bit 31, lock bit 28, N bits 15:8, P bits 17:16) and CPU_AXI_CFG_REG (+0x500: the source in bits 26:24) without changing them, and logs the CPUs' clock as 24 MHz × (N + 1) / 2^P and its source. A read-only kernel line would do as well; it is KRN's choice.
2. **Check it** on the board, and record it with the SID's speed grade, which picks the OPP voltages.
3. **A change, later and only with the buses session:** DCDC2 read through its PMIC driver first (100004-MOB-0007), then a table of the tree's OPPs for this speed grade; raise the voltage before the clock and lower it after; the THS (100004-DRV-0147) watched. Nothing is written before the PMIC's reads work on the board.

## Acceptance criteria

- [ ] On the Zero 3: the boot log names the CPUs' clock and its source, with the build (MC-12.1).
- [ ] The speed grade read and the OPP row it selects written here.
- [ ] Any change of the clock: its voltage set first by the PMIC's driver, the board stable an hour under load, the THS's readings logged. Not started; not claimed.

## Related

- [100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md) (DCDC2), [100004-DRV-0147](100004-DRV-0147-sunxi-ths-the-h616s-thermal-sensors.md) (temperatures).
