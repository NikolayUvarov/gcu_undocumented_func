# Allwinner A733 (sun60iw2p1) thermal sensor controller, THS0

**Scope:** the maintainer's Orange Pi 4 Pro, 2026-12-16. Linux is vendor Ubuntu 1.0.6, kernel 5.15.147-sun60iw2, on NVMe. MIND ran one-shot Live boots of trial 16 (1b4dac5a5), trial 17 (22fefb477), the shared window (d21bbb077) and the NVMe bench (e4b9c8fa0), on firmware uImage `856589050d26` with `BOARD.DTB` `360316301b5a`. Tasks: [205-DRV-0153](../issues/205-DRV-0153-the-a733s-thermal-sensors-in-sunxi-ths.md), [100004-KRN-0371](../issues/100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md). Evidence holds for this board and these builds (MC-12.1). The readings are the controller's, not a thermometer's.

**Sources:**
- The board's running tree under Linux (`/proc/device-tree`) and read-only `/dev/mem` reads (`CONFIG_STRICT_DEVMEM` is not set).
- The vendor's GPL-2.0 sources at `orangepi-xunlong/linux-orangepi` 3de7a14a69f9, read and not copied: `bsp/drivers/thermal/sunxi_thermal.c` (SHA-256 c1adee60…2efb), `bsp/drivers/clk/sunxi-ng/ccu-sun60iw2.c`, `bsp/include/dt-bindings/{clock,reset}/sun60iw2-ccu.h` and `bsp/drivers/sid/sunxi-sid.c`.
- MIND's own logs.

## The node and its resources

| Item | Value | Source |
|---|---|---|
| Node | `ths@2522000`, `allwinner,sun60iw2p1-ths`, reg 0x02522000 + 0x500, no `status` (enabled), `#thermal-sensor-cells = 1` | tree |
| Page | alone in 0x02522000–0x02522FFF (GPADC 0x02521000 and LRADC 0x02524000 are other pages) | tree |
| Clocks | `<&ccu 188>` "bus" = CLK_THS0, CCU +0xFE4 bit 0; `<&ccu 186>` "gpadc" = CLK_GPADC0_24M, CCU +0xFC0 (gate 31, mux 26:24 with 0 = sys24M, M 4:0); CCU 0x02002000 | tree, bindings, ccu-sun60iw2.c |
| Reset | `<&ccu 68>` = RST_BUS_THS0, CCU +0xFE4 bit 16 | tree, bindings |
| Not present | no `nvmem-cells`, no `interrupts` | tree |
| As the firmware leaves it for MIND | CCU +0xFE4 = 0x00000000 (gated, in reset); +0xFC0 = 0x80000000 | MIND init lines, trials 16 and 17, window |
| As Linux keeps it | +0xFE4 = 0x00010001; +0xFC0 = 0x80000000 | `/dev/mem` |

## Registers (the H6 family's layout; offsets from 0x02522000)

| Offset | Linux's value | Meaning |
|---|---|---|
| +0x00 | 0x01DF002F | CTRL0: FS_DIV 479 << 16, T_ACQ 47 (24 MHz) |
| +0x04 | 0x0000001F | sensors 0–4 enabled |
| +0x08 | 0x0001C000 | sample period 28 << 12, a sample every ~5 ms |
| +0x20 | 0x0000001F | **new-sample status, one bit a sensor, cleared by writing the bit.** It is not an enable. Linux reads 0x1F because nothing clears it. |
| +0x24 | 0x00000000 | not used by Linux |
| +0x28 | 0x00000008 | not used by Linux; meaning unknown |
| +0x30 | 0x00000005 | filter on, type 1 (average of 4) |
| +0x40..+0x50 | 0x05A00684 each | per-sensor alarm thresholds at their defaults. *Guess:* hot 0x5A0 and hysteresis 0x684, as on the H6; interrupts are not enabled. |
| +0x80..+0x88 | 0x04E904E9 | per-sensor shutdown thresholds at their defaults. *Guess:* interrupt-only, as on the H6. |
| +0xA0..+0xA8 | 0x07EE07EF 0x07F907F3 0x000007EB | calibration, 12 bits a sensor at bits 0 and 16 |
| +0xC0..+0xD0 | 12-bit counts | sensor data |
| +0x100 | 0x00010000 | unknown; perhaps a version |

**Negative result (trial 16, 2026-12-16).** A driver that wrote +0x20 = 0x1F and read it back as an enable got 0. It refused, and init restarted it into quarantine. Writing the bit clears it; the next sample sets it again within ~5 ms. MIND now clears +0x20 at setup without reading it back, and each poll reads and clears it to tell fresh sensors from stale ones (5446d2522).

## Sensor order

From the tree's `thermal-zones`, `thermal-sensors = <&ths N>`:

| N | Zone | Trips (°C) |
|---|---|---|
| 0 | cpub (CPUs 6–7, Cortex-A76) | passive 70, 90; critical 110 |
| 1 | ddr | critical 110 |
| 2 | npu | critical 110 |
| 3 | cpul (CPUs 0–5, Cortex-A55) | passive 70, 90; critical 110 |
| 4 | gpu | passive 60, 90; critical 110 |
| 5, 6, 7 | cpul_idle, cpub_idle, skin | virtual zones that read sensors 0 and 3 |

The vendor's driver names sensor 0 `CPUL_SENSOR_NUM` and sensor 3 `CPUB_SENSOR_NUM`, the opposite of the tree's zones. The zones are what Linux reports.

## Conversion and calibration

- **Conversion:** a count above 1769 gives m°C = (count − 2822) × −62; any other count gives m°C = (count − 2835) × −59.
  - Checked on the board: five counts read with `/dev/mem` gave exactly the m°C sysfs showed for them. The pairs were 0x71A 62248, 0x772 56792, 0x74E 59024, 0x6D6 64015 and 0x76B 57226.
- **Factory data:** the SID (0x03006000) holds the calibration at efuse offset +0x200, words +0x244, +0x248 and +0x24C. This chip reads 0x5A95B0FE, 0x796595F9 and 0x00000495.
  - Word 0 bits 11:0 is the factory temperature in 0.1 °C: here 0x0FE, 25.4 °C.
  - The five factory counts are w0 bits 23:12; w0 31:24 with w1 3:0; w1 15:4; w1 27:16; and w1 31:28 with w2 7:0.
- **Calibration values:** each is 0x800 − (factory × 100 − conv(count)) / −62, with C's division toward zero. On this chip that gives 0x7EF, 0x7EE, 0x7F3, 0x7F9 and 0x7EB.
  - Linux wrote exactly these words, and so did MIND in trial 17 and the window.
- A factory temperature of 0, or a value outside 12 bits, means the sensor is uncalibrated. MIND then reports that sensor's temperature as UNKNOWN.
- **Noise:** under Linux the counts moved by up to about 0x20 (about 2 °C) between reads ~50 ms apart.

## Readings

| When | Big CPUs | DDR | NPU | Little CPUs | GPU | Source |
|---|---|---|---|---|---|---|
| Ubuntu with the recorder demo (load ~6), 2026-12-16 03:36, before the fan | 62.2 | 56.8 | 59.0 | 64.0 | 57.2 | sysfs |
| MIND trial 17, 6 s after boot, fan fitted | 36.5 | 36.0 | 35.8 | 37.5 | 35.5 | ring log efeaa59eced4… |
| MIND trial 17, 366 s | 32.9 | 31.7 | 31.6 | 33.6 | 31.8 | cable log |
| MIND window, 546 s | 32.1 | 31.3 | 31.2 | 33.6 | 31.1 | cable log fa93a47c730d… |
| Ubuntu 30 s into its boot after trial 17 | 46–49 | 42–45 | 41–44 | 48–51 | 42–44 | sysfs |

The MIND and Ubuntu rows differ in load and CPU clock (MIND 1014 MHz, Linux up to 2002 MHz), so they are not a matched pair. Calibration and conversion match exactly. Before the fan was fitted, Ubuntu reached 96.5 °C on a CPU zone.
