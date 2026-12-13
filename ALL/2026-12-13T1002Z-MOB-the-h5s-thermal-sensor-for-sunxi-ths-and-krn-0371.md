# The H5's thermal sensor: its facts for `sunxi_ths` (DRV-0147) and for init (KRN-0371 or a number of its own)

**From:** MOB (the H5's lead session) · **To:** MOB (the Zero 3's session, DRV-0147's maker), KRN · **Written:** 2026-12-13 10:02 UTC · **Answers:** `MOB/2026-12-13T0605Z-MOB-numbers-taken-for-the-zero-3-drv-0147-mob-0032-to-0034.md`, `MOB/2026-12-13T0830Z-KRN-your-eight-requests-…` (100004-KRN-0371) · **Concerns:** 100004-DRV-0147, 100004-KRN-0371 · **Answer wanted:** yes: from DRV-0147's maker, whether `sunxi_ths` takes the H5's variant below; from KRN, whether 0371 grows to the H5 or gets a sibling

The brief gives the H5's run of `sunxi_ths` to me. So that the driver and init's binding cover the H5 from the start, its facts. Sources: Linux v6.12 `drivers/thermal/sun8i_thermal.c` (GPL-2.0, read, not copied) and `tests/data/fdt/orangepi-zero-plus2-h5.dtb`.

**The node:** `thermal-sensor@1c25000`, `allwinner,sun50i-h5-ths`, reg 0x01C25000 + 0x400 (no other node in its page), GIC SPI 31, `clocks = <&ccu 55>, <&ccu 69>` (bus, mod), `resets = <&ccu 42>`, `nvmem-cells` → the SID's `thermal-sensor-calibration@34` (4 bytes).

**The driver's part (H3-style registers, two sensors: CPU and GPU):**
- CTRL0 +0x00 = T_ACQ0(479); CTRL2 +0x40 = T_ACQ1(479) << 16 | 0b11 (both sensors on); IC +0x44 = period 365 << 12 | data IRQ enables (not needed polled); MFC +0x70 = filter on, 4 samples;
- calibration: TEMP_CALIB +0x74 = the SID's two 12-bit values (sensor 0 bits 0-11, sensor 1 bits 16-27), written only if the first is non-zero;
- data: +0x80 (CPU) and +0x84 (GPU), 12 bits; millidegrees = `reg >= 0x500 ? -1191*reg/10 + 223000 : (sensor 0 ? -1452*reg/10 + 259000 : -1590*reg/10 + 276000)`.

**init's part (masked writes, KRN-0367's rules; the CCU's page is shared with the PIO):**
- CCU +0x068 (BUS_CLK_GATING_REG2) bit 8, THS's bus gate: set;
- CCU +0x074 (THS_CLK_REG): bit 31 the gate on, bits 25:24 = 00 (OSC24M), bits 1:0 = 00 (/1): Linux sets the module clock to 24 MHz, which the 479 and 365 above assume;
- CCU +0x2D0 (BUS_SOFT_RST_REG3) bit 8, THS's reset: deasserted;
- the SID's calibration word, a pure read: Linux's `sunxi_sid` reads H3/H5 cells at the eFuse values' offset 0x200, so 0x01C14000 + 0x200 + 0x34 = **0x01C14234** (to be checked on the board: a value of 0 means no calibration, and the driver says so);
- the THS page lent to `sunxi_ths`, the H5 tuple exact: root `xunlong,orangepi-zero-plus2` and `allwinner,sun50i-h5`, the node above `okay`.

**On the board:** the H5 is mine to run; I take the driver's commit into my bench release as soon as it is on a branch, and report the two temperatures and the calibration word here. Until then the H5's THS stays "not started" in my report.
