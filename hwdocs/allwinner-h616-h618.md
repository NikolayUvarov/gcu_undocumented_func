# Allwinner H616/H618 — what MIND Core learned on the Orange Pi Zero 3

**Scope:** one board, the maintainer's Orange Pi Zero 3 (2 GB), U-Boot v2026.10 and TF-A v2.15.0 from `scripts/boards.toml`, 2026-11-29 to 2026-12-13. What runs on it and how it is worked: [docs/boards/orangepi-zero3-h618.md](../docs/boards/orangepi-zero3-h618.md). Shared blocks: [allwinner-common-blocks.md](allwinner-common-blocks.md). Display: [allwinner-de2-de33-hdmi.md](allwinner-de2-de33-hdmi.md). Ethernet: [allwinner-sun8i-emac.md](allwinner-sun8i-emac.md). PMIC: [axp313a.md](axp313a.md). Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** Linux v6.12's tree of the board in `tests/data/fdt/orangepi-zero3-h618.dtb`; U-Boot v2026.10 and TF-A v2.15.0 at the pinned tags, and the board's built U-Boot `.config`; the H616 user manual v1.0, cited by the issues by section — **it is not in the repository**, so those citations cannot be checked from here; the issues and messages named in each line. Several board records exist only on the unlanded branches `claude/100004-MOB-zero3-devices`, `agy/100004-KRN-0371-ths-in-init` and `agy/100004-KRN-0372-zero3-cpu-clock-line` (returned in round 70e9be57, 2026-12-16), or in landing requests on `internal-dev-messages`; they say so.

**Status words:** *board* (with the build; *main* = a release built from a `main` commit), *host*, *source*, *branch*, *guess*, as in [allwinner-h5.md](allwinner-h5.md).

## Identity and firmware

- The H618 reports itself as the H616: TF-A prints `Detected Allwinner H616 SoC (1823)`; the SPL prints `DRAM: 2048 MiB`. *board*, 2026-11-29 ([100004-MOB-0003](../issues/100004-MOB-0003-the-first-boot-on-the-h618.md)).
- LPDDR4 at `CONFIG_DRAM_CLK=792`. *source* (the built `.config`).
- **TF-A's BL31 runs from DRAM** at 0x40000000–0x4003FFFF (`SUNXI_BL31_IN_DRAM`) and adds `reserved-memory/tf-a@40000000`; Linux's tree already has `secmon@40000000` (0x40000, `no-map`). *source*. `physmap`'s free RAM starts at 0x40040000. *board*.
- **TF-A drives R_I2C itself** at boot: it opens R_PRCM +0x19C, sets PL0/PL1 to function 3, reads the AXP's register 0x03 (accepting 0x48, 0x4B, 0x4C) and sets no regulator; at PSCI `SYSTEM_OFF` it sets the AXP313's register 0x1A bit 7. *source* (`plat/allwinner/sun50i_h616/sunxi_power.c`). The power-off is not run.
- **TF-A's PSCI reset works here:** the board came back from `REBOOT VIA PSCI SYSTEM_RESET` in 27 s even before the watchdog backstop (2026-11-29, `fast-test` 79e8ff7ac). *board*. (On the H5 it did not: [allwinner-h5.md](allwinner-h5.md#negative-results).)
- **The kernel's board line:** `GICV2 GICD=0x3021000 GICC=0x3022000 … UART=0x5000000 16550 SHIFT 2 WIDTH 4 … TIMER PPI 27 CPUS 4 PSCI SMC`; `27 DEVICE NODES TO LEND, 9 OF THEM SHARING A PAGE`; `PROTECTION: PXN`. *board*, `fast-test` 5bf3e32b1 (message `KRN/2026-11-29T1003Z-MOB-the-orange-pi-zero-3s-first-boot-and-a-heartbeat-on-its-green-led.md`).
- U-Boot on this card has no video (`CONFIG_VIDEO` off) and no network (`CONFIG_NO_NET`), so the loader starts with no GOP. *source*.
- Without the card the board boots from its SPI NOR, shows a picture and that boot fails (the maintainer, 2026-11-29, [100004-MOB-0014](../issues-done/100004-MOB-0014-the-cards-u-boot-lights-the-status-led.done)).

## Address map

From Linux v6.12's tree (*source*); "used" means MIND Core uses it on `main`.

| Block | Address | GIC SPI | Note |
|---|---|---|---|
| syscon | 0x03000000 | — | used (SRAM C, EMAC clock register) |
| CCU | 0x03001000 | — | used through `NODE_UPDATE` |
| DMA | 0x03002000 | — | not driven |
| SID | 0x03006000 | — | read by the branch's thermal and CPU-clock code |
| Watchdog | 0x030090A0 (0x20) | 50 | `sun50i-h616-wdt`, `sun6i-a31-wdt`; the kernel's |
| PIO | 0x0300B000 (0x400) | — | ports 0x24 apart |
| GIC-400 | GICD 0x03021000, GICC 0x03022000 | — | used |
| IOMMU | 0x030F0000 | 61 | **not driven** |
| SMHC0, SMHC1, SMHC2 | 0x04020000, 0x04021000, 0x04022000 | SMHC0 35 | SMHC0 the microSD (used); SMHC1 the UWE5622's, disabled; SMHC2 eMMC, disabled |
| UART0–5 | 0x05000000 + n × 0x400 | 0–5 | only UART0 enabled. **UART1–3 share UART0's page; UART4 and UART5 are in the next page, 0x05001000** |
| I2C0–4 | 0x05002000–0x05003000 | — | disabled |
| SPI0, SPI1 | 0x05010000, 0x05011000 | 12, — | SPI0 enabled (the NOR), used |
| EMAC0 | 0x05020000 (64 KiB) | 14 | used |
| GPADC, THS, LRADC | 0x05070000, 0x05070400, 0x05070800 | THS 19 | one 4 KiB page; only the THS enabled |
| MUSB | 0x05100000 | 25 | `dr_mode` peripheral |
| USB PHY | 0x05100400; PMU 0–3 at 0x05101800, 0x05200800, 0x05310800, 0x05311800 | — | |
| HCI0 EHCI/OHCI | 0x05101000 / 0x05101400 | — | disabled |
| HCI1 EHCI/OHCI | 0x05200000 / 0x05200400 | 28 / 29 | the USB-A socket; used |
| HCI2, HCI3 | 0x05310000, 0x05311000 | — | disabled |
| DE33, TCON TOP, TCON TV 0, HDMI, HDMI PHY | 0x01000000, 0x06510000, 0x06515000, 0x06000000, 0x06010000 | — | **not in the tree**; the kernel adds them ([display file](allwinner-de2-de33-hdmi.md)) |
| RTC | 0x07000000 (its page alone) | 104 | used |
| R_CCU | 0x07010000 (0x210) | — | used |
| R_PIO | 0x07022000 | — | |
| IR | 0x07040000 | — | disabled |
| R_I2C | 0x07081400 | 105 | used (the AXP313A) |
| RSB | 0x07083000 | — | disabled |

## Register reads and writes seen on the board

Each from the kernel's `REGISTER +off: old -> new` lines (or a driver's line), on the build named.

| Register | Seen | Build |
|---|---|---|
| CCU +0x000 PLL_CPUX_CTRL | 0xBA002900, read only | branch 2388f7d51, release 202612131831 |
| CCU +0x500 CPU_AXI_CFG | 0x03000301, read only | the same |
| CCU +0x040 PLL_VIDEO0 | 0x08006203 → 0xB8006202 (locked) | main 7ffb81e37 ([display file](allwinner-de2-de33-hdmi.md)) |
| CCU +0x940 SPI0_CLK | 0 → 0x80000000 | release 202612131158 (4297b6f63, now in `main`) |
| CCU +0x96C SPI_BGR | 0 → 0x00010001 | the same |
| CCU +0x970 EMAC 25 MHz | → 0xC0000000 | main 7ffb81e37 (recorded on the branch) |
| CCU +0x97C EMAC_BGR | 0 → 0x00010001 | the same |
| CCU +0x9FC THS_BGR | 0 → 0x00010001 | branch 07c58293c, release 202612131930 |
| R_CCU +0x19C R_TWI_BGR | 0x00010001, nothing written | release 202612130721 (72f0b75d4, now in `main`) |
| R_PIO +0x00 PL_CFG0 | 0x00000033, nothing written | the same |
| PIO +0x48 PC_CFG0 | 0x75555777 → 0x75544474 (PC0, PC2–PC4 to function 4) | release 202612131158 |
| PIO +0x120 PI_CFG0 | 0x77777777 → 0x27222222 (and the PI registers after it) | main 7ffb81e37 (recorded on the branch) |
| syscon +0x00 | 0x7FFFFFFF → 0x7FFEFFFF (bit 16, for the THS) | branch 07c58293c |
| syscon +0x04 | 0x01000000 (SRAM C to the CPU) → 0 | main ([display file](allwinner-de2-de33-hdmi.md)) |
| syscon +0x30 (EMAC clock) | 0x00058000 → 0x00051C06 | main 7ffb81e37 |
| SID +0x200 | speed grade 0x2000 (low 16 bits) | branch 2388f7d51 |

- R_TWI_BGR and PL0/PL1 were left set by the firmware; TF-A's code sets exactly these values, so TF-A probably left them (*guess*).
- PC3–PC6 read function 5 before `init`'s write, which nothing here explains. *board*.
- The AHB3 divider (+0x51C), on which the EMAC's MDC depends, has never been read.

## The CPU clock (branch only)

- `THE CPUS' CLOCK: 1008.000 MHZ FROM PLL_CPUX; PLL_CPUX 24 MHZ X 42 / 1 = 1008000 KHZ, ON, LOCKED; SPEED GRADE 0x2000; PLL_CPUX_CTRL 0xBA002900, CPU_AXI_CFG 0x03000301: READ ONLY, NOTHING WRITTEN`. *board*, release 202612131831, branch `agy/100004-KRN-0372-zero3-cpu-clock-line` ([100004-KRN-0372](../issues/100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md); landing request `LANDING/2026-12-13T1858Z-MOB-ready-100004-krn-0372-zero-3-cpu-clock-line.md`).
- It matches `CONFIG_SYS_CLK_FREQ=1008000000`, which U-Boot's SPL sets after DCDC2 is set to 1000 mV. *source*.
- Decoded: N (bits 15:8) = 41, so × 42; P = 0; enable bit 31, lock bit 28. Bits 29, 27 and 25 are set too; reading them as lock enable and output gate, as on the A733, is a *guess*. CPU_AXI_CFG's source 3 is PLL_CPUX; its bits 9:8 = 3 and 1:0 = 1 are not decoded (the APB and AXI dividers, *guess*).
- The tree's OPP table at 1008 MHz asks 0.90–1.02 V by speed bin; the board's DCDC2 reads 1.00 V. Which bin 0x2000 is was not established (Linux's translation of the H616's speed grade is not in a local source).

## Thermal sensors (branch only)

- Four sensors, in the order GPU, VE, CPU, DDR, in the page shared with the disabled GPADC and LRADC. CTRL0 = 479 << 16 | 47; filter 0x5 (average of 4); period 365 << 12 (0.25 s); enable 0xF; +0x20 a write-1-to-clear status. m°C = 263 655 − count × 81. Calibration from the SID at +0x214 (8 bytes), by Linux's `sun50i_h6_ths_calibrate`. *source* (the branch's `sunxi_ths/src/ths.rs`, from Linux v6.12's `sun8i_thermal.c` as its comment says; not checked here).
- Before start: CCU +0x9FC opened, syscon +0x00 bit 16 cleared. The display's SRAM C bit is +0x04 bit 24 and the video engine's +0x00 bit 0, so bit 16 is neither; the 1920x1080 screen stayed lit after the write. *board*.
- **Read:** calibration written GPU 0x7C2, VE 0x7BC, CPU 0x7C1, DDR 0x7CC; at 4.9 s GPU 44.7 °C, VE 44.3, CPU 44.9, DDR 43.0. *board*, release 202612131930, branch `agy/100004-KRN-0371-ths-in-init` (landing request `LANDING/2026-12-13T1938Z-MOB-ready-100004-krn-0371-sunxi-ths-in-init.md`). Not compared with Linux or a thermometer; no rise under load shown.
- The tree's trips: CPU 60 °C and 70 °C passive, 110 °C critical; the others 110 °C critical. *source*.
- **Against the A733** ([a733-ths.md](a733-ths.md)): there 5 sensors, a page of their own, calibration at SID +0x244–0x24C with no nvmem cell, and about 5 ms between samples.

## Port C: the LEDs' bank

- PC12 the red power LED (`default-state on`), PC13 the green status LED, both active high. PC13: CFG1 0x0300B04C bits 22:20 = 001 (U-Boot made it an output), DAT 0x0300B058 bit 13. *source*, *board*.
- Port C also holds SPI0's PC0 and PC2–PC4, the AXP313A's interrupt on PC9 (level low), the USB-A socket's VBUS switch on PC16 and the absent eMMC's pins. *source*.
- **Negative result:** the first SPI release (202612130746) failed its trial with `[INIT] sunxi_spi FAILED: Rights`: the kernel refused any `NODE_UPDATE` in the LED's bank. Since [100004-KRN-0367](../issues/100004-KRN-0367-node-update-in-the-status-leds-bank.md) it refuses only CFG1 bits 23:20, any write to DAT, DRV0 bits 27:26 and PULL0 bits 27:26, and a mask of 0 is a pure read. *board*, *main*.
- The PIO page cannot be lent to a driver while the LED's bank is the kernel's; lending single pins is [100004-KRN-0369](../issues/100004-KRN-0369-one-pin-lent-to-a-driver.md), not made.

## UART5

0x05001400, SPI 5, disabled; the tree has no pin group for it (UART0's is PH0/PH1). Its pins on PH2/PH3 (header pins 8 and 10) are to be checked on the board. It needs a U-Boot `tree-enable` entry ([100004-KRN-0370](../issues/100004-KRN-0370-the-zero-3s-uart5-in-init.md)). Nothing run.

## RTC

**Sources:** `rtc/src/sunxi.rs`; [100004-MOB-0016](../issues/100004-MOB-0016-the-boards-clock-so-their-updates-apply.md), [100004-MOB-0021](../issues-done/100004-MOB-0021-the-boards-rtc-keeps-time.done); messages `NET/2026-12-03T0534Z-MOB-timed-past-an-hour-on-the-zero-3-and-a-set-every-minute.md`, `NET/2026-12-13T1834Z-MOB-100004-net-0105-zero-3-six-hour-timed-confirmed.md`.

- `allwinner,sun50i-h616-rtc` at 0x07000000, its page alone. RTC_DAY_REG 0x10 is a 16-bit day count; the manual names no epoch, and MIND counts from 1970-01-01 as Linux and Allwinner do, up to 2099-12-31. HH_MM_SS has no weekday. LOSC_CTRL at power-on 0x00004010; only its access bits are named, and `rtc` writes nothing else there. *source*, *board* (2026-11-30).
- **No 32 kHz crystal input** on the package; HOSC's 32 kHz reaches only X32KFOUT. The RTC runs on the internal 16 MHz RC, /32/N at power-on. *source*.
- **INTOSC_CLK_AUTO_CALI 0x0C:** K's integer part 31:22 and fraction 21:5 (read only); bit 4 RC enable; 3:2 the count (128 ms = 10); bit 1 calibration on; bit 0 the source (1 = calibrated). The RC's frequency = K × 32 768 = the register >> 7 Hz. The manual's default, 0x01E80000, does not fit its own fields. *source*.
- **Uncalibrated, the RC ran about 15 % slow:** `timed`'s corrections were +8396 to +9470 ms a round about 61 s apart, over 58 rounds (2026-11-30, `fast-test` 9eb773fff). *board*.
- **Calibrated** (`rtc` sets the 128 ms count, waits 300 ms, takes K only within 341–635, then checks a counter second at 970–1030 ms): K = 431.909 (RC at 14 152 kHz) on 2026-11-30; over 40 boots to 2026-12-13, K 425.9–439.7 (RC 13.96–14.41 MHz), so the RC sits about 12 % under its nominal 16 MHz. The rate: about 2 ppm over 41 min (4 ms), 14 ppm over 592 s across a restart. *board*.
- **A constant phase stays:** −738 to −755 ms on 2026-11-30, −527 to −546 ms after that day's power-on, −505 ms at the first set on `main` f401d5ecf and −451 ms six hours later. A write to HH_MM_SS lands at the counter's own next second and no register resets the sub-second counter, so `timed`'s sets cannot move the phase (*guess* on the mechanism, MOB-0021). *board*.
- The calibration survives a restart and is lost at power-off. *board*.

## State the firmware leaves (besides the tables above)

- EHCI1 found running and OHCI1 operational with its HCCA in U-Boot's memory (0xBBF31F00); the kernel halts both ([100004-KRN-0307](../issues/100004-KRN-0307-the-firmwares-usb-stopped-before-its-memory-joins-the-pool.md)). *board*, `fast-test` afb3a8e54.
- SMHC0: CLKCR 0x00010000, WIDTH 1, NTSR 0x81710000, THLDC 0x02000001, SAMP_DL 0x80. *board*.
- R_I2C: STATUS 0xF8, CCR 0x58, LCR 0x3A; SPI0: GCR 0x80, TCR 0x87, CCR 0x2. *board* ([profile evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md)).
- U-Boot adds a `local-mac-address` derived from the SID to the EMAC's node even without network ([allwinner-sun8i-emac.md](allwinner-sun8i-emac.md)).
- **Memory:** `MEMORY: 1883 MIB` at first; [100004-KRN-0301](../issues/100004-KRN-0301-boot-services-memory-joins-the-frame-pool.md) took 82 032 KiB of boot-services memory into the pool (`fast-test` afb3a8e54); 1956 MiB in the frame pool on `main` 7ffb81e37 (recorded on the branch). *board*.
- The tree names no `dma-coherent`: DMA regions are mapped uncached ([100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done)). The IOMMU is not driven, so every DMA master reads physical addresses. *board*, *source*.

## Open

- Which speed bin 0x2000 is, and the CPU's voltage it asks; any change of the CPU clock (DCDC2 first).
- The thermal readings against Linux on the same board, and under load.
- An H616 manual in a place the repository can cite.
