# Allwinner A733 (sun60iw2p1) CPU clocks

**Scope:** the maintainer's Orange Pi 4 Pro, 2026-12-16. Linux is vendor 5.15.147-sun60iw2. MIND's firmware is the EDK2 candidate uImage `856589050d26`, chained from the SPI U-Boot. Task: [205-DRV-0153](../issues/205-DRV-0153-the-a733s-thermal-sensors-in-sunxi-ths.md).

**Sources:**
- The vendor's GPL-2.0 `bsp/drivers/clk/sunxi-ng/ccu-sun60iw2-cpupll.c` at `orangepi-xunlong/linux-orangepi` 3de7a14a69f9, read and not copied.
- Linux's `clk_summary`, cpufreq and `/dev/mem` reads, and MIND's boot line.

## The block

| Item | Value |
|---|---|
| Node | `cpupll_ccu@8870000`, `allwinner,sun60iw2-cpupll`, reg 0x08870000 + 0x3034 |
| Crystal | 26 MHz dcxo: the PLLs run from it (`clk_summary`: dcxo 26000000; sys24M is separate) |
| PLLs | +0x0000 back-up PLL (N 15:8, M 3:0); +0x1000 little cluster; +0x2000 big cluster; +0x3000 DSU (N 15:8; enable 31, LDO 30, lock-enable 29, lock 28, output 27) |
| CPU clocks | +0x101C, +0x201C, +0x301C: mux 26:24 (0–2 dcxo, 3 its own PLL, 4 pll-peri0-2x, 5 the back-up PLL), P 17:16 |

## As Linux runs them (ondemand at full load)

| Clock | Register | Rate |
|---|---|---|
| Little (CPUs 0–5) | 0xF8804500 (N 69), mux 3, P 0 | 1794 MHz |
| Big (CPUs 6–7) | 0xF8804D00 (N 77), mux 3 | 2002 MHz |
| DSU | 0xF8801E00 (N 30), 0x301C 0x03000105 | 780 MHz |
| Back-up PLL | 0xF8104A00 (N 74, M 0) | 1924 MHz |

The cpufreq tables are: little 416, 780, 1014, 1196, 1404, 1508, 1612, 1716 and 1794 MHz; big the same list plus 1898, 1950 and 2002 MHz. Every value is the 26 MHz crystal times N.

## As the firmware leaves them for MIND

MIND's boot line, the same in trial 16, trial 17, the window and the NVMe run: `LITTLE 1014.000 MHZ FROM ITS PLL (PLL N 39 ON LOCKED); BIG 1014.000 MHZ FROM ITS PLL (PLL N 39 ON LOCKED); DSU 780.000 MHZ FROM ITS PLL (PLL N 3…`.
- Both clusters run at 1014 MHz (N 39) and the DSU at 780 MHz.
- MIND writes none of these registers.

**Negative result.** The log cut this line at about 200 characters, so the raw register words it ends with were not seen. A shorter line would keep them.
