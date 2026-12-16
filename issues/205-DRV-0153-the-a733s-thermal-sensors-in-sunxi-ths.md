# 205-DRV-0153 — The A733's thermal sensors in `sunxi_ths`: calibration, the tree's trips, and a restart at a critical trip

**Type:** driver (`sunxi_ths`), with init's part asked of KRN · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** in progress (2026-12-16: driver, binding and host tests made; board run pending) · **Blocked by:** KRN's review of init's part (the binding on 100004-KRN-0371's table, the restart-only lifecycle client, the CPU clock line) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-5.1, MC-6.4, MC-12.1, MC-12.3

## Problem

MOB's request "A733 peripheral work after first boot", P1 thermal, in `requests-DRV.md`, for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- The Orange Pi 4 Pro reached 96.5 °C in Ubuntu before cooling was fitted (radiators and a fan were added on 2026-12-15, per the recorder team's notes).
- MIND Core reads none of the A733's temperatures, so a Live run says nothing when the chip heats.
- The H616/H5 driver (100004-DRV-0147) does not fit: the A733's block has five sensors, its own conversion, calibration and SID layout.

## Linux reference on the board, 2026-12-16

Ubuntu on NVMe, Linux 5.15.147-sun60iw2, the recorder demo running (load average 6). Read-only: sysfs, `/proc/device-tree` and `/dev/mem` peeks.

- **The node:** `ths@2522000`, `allwinner,sun60iw2p1-ths`, reg 0x02522000 + 0x500, alone in its page (GPADC at 0x02521000, LRADC at 0x02524000). `clocks = <&ccu 188>, <&ccu 186>` ("bus", "gpadc"), `resets = <&ccu 68>`. No `nvmem-cells`, no interrupt.
- **Clocks and reset** (vendor `ccu-sun60iw2.c` and its bindings): CLK_THS0 is CCU +0xFE4 bit 0, RST_BUS_THS0 +0xFE4 bit 16, CLK_GPADC0_24M is +0xFC0 (gate 31, mux 26:24, M 4:0). Linux left 0x00010001 and 0x80000000.
- **The setup Linux left:** CTRL0 0x01DF002F, ENABLE 0x1F, PERIOD 0x0001C000, +0x20 0x1F, filter 0x5.
- **The sensors**, from the tree's thermal zones: 0 the big CPUs, 1 the DRAM, 2 the NPU, 3 the little CPUs, 4 the GPU. Zones 5 to 7 ("idle", "skin") are virtual and read sensors 0 and 3.
- **The conversion** (vendor `sunxi_thermal.c`, `sun60iw2_calc_temp`): m°C = (count − 2822) × −62 above count 1769, else (count − 2835) × −59. Five counts read together with sysfs matched exactly: 0x71A 62.248 °C, 0x772 56.792, 0x74E 59.024, 0x6D6 64.015, 0x76B 57.226.
- **The calibration:** the SID's three words at 0x03006244 (efuse values from +0x200, offsets 0x44, 0x48, 0x4C). The factory temperature was 25.4 °C. Computed as `sun60iw2_ths_calibrate` does, they give 0x7EF 0x7EE 0x7F3 0x7F9 0x7EB. Linux had written exactly those words: 0x07EE07EF 0x07F907F3 0x000007EB.
- **Trips:** both CPU zones passive at 70 and 90 °C, critical at 110 °C. GPU passive at 60 and 90 °C, critical at 110 °C. NPU and DRAM critical at 110 °C.
- **The CPU clocks** (vendor `ccu-sun60iw2-cpupll.c`, block 0x08870000): little 0xF8804500 (N 69), big 0xF8804D00 (N 77), DSU 0xF8801E00 (N 30), all from their own PLL with P 0. From the 26 MHz dcxo these are 1794, 2002 and 780 MHz, as `clk_summary` and cpufreq reported.

## Plan

1. **The driver** (`sunxi_ths/src/a733.rs`):
   - the setup as Linux's, each register read back. Registers that all read zero are called unclocked.
   - the calibration from `sid=` (24 hex digits). A missing factory temperature, a value outside 12 bits, or a half that does not take its value leaves that sensor's temperature **UNKNOWN**. The log never shows a guessed number.
   - polling each second. A count of 0 or 0xFFF, or a value outside −40..150 °C, is unknown. Ten polls with no count changing are **stale**: every temperature is unknown until one moves.
   - one line a minute, and at once when a sensor moves 5 °C. A line when a trip of the tree is reached, and when the sensor falls 3 °C below it.
   - **Protection:** a critical trip held for three polls asks init for an orderly restart. This uses a lifecycle client badged to ask only that. One-shot MIND runs return to Ubuntu, whose cpufreq cooling and critical shutdown apply. Without the client there is only the line.
2. **init's part, KRN's** (asked in `KRN/` on `internal-dev-messages`):
   - 100004-KRN-0371's table gets an A733 profile on the exact root. The SID is found at its address, since the tree has no cell. The page must be unshared.
   - masked writes +0xFE4 (mask 0x00010001) and +0xFC0 (mask 0x8700001F, value 0x80000000), each read first.
   - the SID's three words read with mask 0 and passed as `sid=`. The SID is never lent.
   - on the A733 only, a `BADGE_REBOOT` lifecycle client for `sunxi_ths`.
   - one boot line of the CPU clocks from seven mask-0 reads of the CPU PLL block (`common/a733_cpu_clock.rs`).
3. **Not here:** slowing load at a passive trip. MIND has no frequency or idle control, and a sensor driver should not hold process control. KRN is asked for the mechanism. No clock or voltage is raised or written.

## Acceptance criteria

- [x] Host tests: `tests/sunxi_ths_host.rs` (8 A733 cases: Linux's setup, the board's conversion and calibration vectors, unknown and out-of-range values, trips with hysteresis, one restart after three critical polls, stale counts), `tests/sunxi_ths_nodes_host.rs` (4 A733 cases on a synthetic vendor-shaped tree), `tests/a733_cpu_clock_host.rs` (3 cases). The captured board tree (not in the repository) bound THS 20, CCU 10, SID 18 and the CPU PLL block 9 with 85 nodes and none left out.
- [x] `sunxi_ths` and `init` build for aarch64.
- [ ] On the A733, with the build and firmware named: init's writes and `sid=`, the calibration words equal to Linux's, five temperatures compared with a matched Ubuntu reading, and the CPU clock line.
- [ ] KRN's review of init's part, and its landing.
- [ ] A passive-trip load limit, from KRN's answer.

Host tests are not evidence of the board (MC-12.1), and readings are the controller's, not a thermometer's.

## Related

- [100004-DRV-0147](100004-DRV-0147-sunxi-ths-the-h616s-thermal-sensors.md) and [100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md): the driver and binding this extends (branch `agy/100004-KRN-0371-ths-in-init`).
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [bring-up record](../docs/boards/orangepi4pro-a733-bringup.md).
- Vendor reference (GPL-2.0, read): `orangepi-xunlong/linux-orangepi` at 3de7a14a69f9, `bsp/drivers/thermal/sunxi_thermal.c` (SHA-256 c1adee60…2efb), `bsp/drivers/clk/sunxi-ng/ccu-sun60iw2.c`, `ccu-sun60iw2-cpupll.c`, `bsp/drivers/sid/sunxi-sid.c`.
