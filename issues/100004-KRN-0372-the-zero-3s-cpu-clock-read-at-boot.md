# 100004-KRN-0372 — The Zero 3's CPU clock read at boot: one line, nothing written

**Type:** `init` · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P3 · **Status:** open · **Blocked by:** [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md) (a mask of 0 writes nothing) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

Request 2 of MOB's message of 2026-12-13 (`KRN/2026-12-13T0715Z-MOB-zero-3-thermal-sensors-cpu-clock-and-the-screens-mode.md` on `internal-dev-messages`), for 100004-MOB-0032.

- Nobody knows at what clock U-Boot leaves the Zero 3's CPUs.
- Nothing will change the clock before the PMIC's reads ([100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)) and the thermal sensor ([100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md)) work.

## Plan

One line from init at boot, on the Zero 3's tuple only, from reads with a mask of 0:

- the CCU's `PLL_CPUX_CTRL_REG` (+0x000): the clock is 24 MHz × (N + 1) / 2^P, with N bits 15:8, P bits 17:16 and the lock bit 28;
- `CPU_AXI_CFG_REG` (+0x500): the CPUs' source, bits 26:24, where 3 is PLL_CPUX;
- the SID's `cpu-speed-grade` (+0x200, 2 bytes), which picks the OPP voltages.

**Nothing is written,** and nothing else is read. A mask of 0 must be a pure read first: today `NODE_UPDATE` writes the old value back, and a write to `PLL_CPUX_CTRL_REG` is not something to do for a log line.

## Acceptance criteria

- [ ] A host test of the line's arithmetic from the registers' values.
- [ ] The QEMU suites unchanged.
- [ ] On the Zero 3, the line recorded with the firmware and build IDs, and compared with what Linux reports on the same board. A compile is not evidence (MC-12.1).

## Related

- [100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md) and [100004-KRN-0373](100004-KRN-0373-the-zero-3s-first-screen-in-the-asked-mode.md): the other two requests of the same message.
