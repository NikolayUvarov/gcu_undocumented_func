# Allwinner H5 — what MIND Core learned on the Orange Pi Zero Plus 2

**Scope:** one board, the maintainer's Orange Pi Zero Plus 2 (silkscreen "Orange Pi2 Rev1.0") with the Orange Pi Zero expansion board, U-Boot v2026.10 and TF-A v2.15.0 from `scripts/boards.toml`, 2026-11-29 to 2026-12-13. What runs on the board and how it is worked: [docs/boards/orangepi-zero-plus2-h5.md](../docs/boards/orangepi-zero-plus2-h5.md). Blocks the H5 shares with the H616 (SMHC, EHCI/OHCI, the A31 watchdog, TWI): [allwinner-common-blocks.md](allwinner-common-blocks.md). Display: [allwinner-de2-de33-hdmi.md](allwinner-de2-de33-hdmi.md). Wi-Fi module: [bcm43430-ap6212a.md](bcm43430-ap6212a.md). Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** the Allwinner H5 user manual rev. 1.0 (cited by section; not stored here); Linux v6.12's tree of the board in `tests/data/fdt/orangepi-zero-plus2-h5.dtb`; U-Boot v2026.10 and TF-A v2.15.0 at the tags `scripts/boards.toml` pins; the issues named in each line; board logs as the profile's [evidence](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md) records them.

**Status words:** *board* — seen on the board, with the build (*main* = a release built from a `main` commit; otherwise the branch or `fast-test` card is named); *host* — a host test against a model; *source* — read in the manual, a tree or a source as named; *branch* — code or record not in `main`; *guess* — inferred, not established.

## Identity and boot chain

- TF-A prints `Detected Allwinner H5 SoC (1718)`; then `PMIC: Assuming H5 reference regulator design` (no PMIC) and `Found U-Boot DTB at 0x20a01a0`. *board*, 2026-11-30 and 2026-12-13 ([100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done)).
- The boot ROM reads the SPL at 8 KiB of the card (sector 16, `eGON.BT0` at byte 4); the SPL loads BL31 and U-Boot. TF-A's platform for the H5 is `sun50i_a64`. *source* ([100004-MOB-0001](../issues/100004-MOB-0001-the-boards-sd-card.md)).
- **EL2:** TF-A hands U-Boot over at EL2 and the board's defconfig lacks `ARMV8_SWITCH_TO_EL1`, so U-Boot's UEFI starts our loader at EL2. *source*. The kernel goes on at EL1 ([100004-PRT-0014](../issues/100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md)): `ENTERED AT EL2`, then `INIT STARTED`, 4 of 4 processors online. *board*, main 7ffb81e37, 2026-12-13.
- U-Boot proper (a `fast-test` afb3a8e54 card, 2026-11-30, its `dm tree` and `bdinfo`): `WDT: Not starting watchdog@1c20ca0`; `In: serial,usbkbd`, `Out: serial,vidconsole`; MMC numbering `mmc@1c0f000: 0, mmc@1c10000: 2, mmc@1c11000: 1`; UART1 (`serial@1c28400`) and `psci` not probed; the reset path is `wdt_reboot` on the watchdog (`CONFIG_SYSRESET_WATCHDOG`, no `CONFIG_SYSRESET_PSCI`, no `smc` command). *board* (MOB-0002; [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done)).
- `bdinfo`: DRAM at 0x40000000, size 0x20000000; U-Boot relocated to 0x5DF65000, its tree at 0x59F3DAD0, TLB at 0x5FFF0000, `lmb` reserving 0x58F3DAC0–0x5FFFFFFF; serial at 0x01C28000, width 4, shift 2, clock 24 MHz; with a monitor the frame buffer at 0x5E000000, 2560x1440x32. *board*, 2026-11-30.
- Linux's tree has no `/memory` node; U-Boot adds one and the loader takes the UEFI map ([100004-PRT-0013](../issues-done/100004-PRT-0013-the-allwinner-boards-trees.done)). *source*, *host*.

## Address map

From Linux v6.12's tree of the board (*source*, `tests/fdt_host.rs`, `tests/nodes_host.rs`); "used" means MIND Core uses it on `main`.

| Block | Address | GIC SPI | Note |
|---|---|---|---|
| GIC-400 | GICD 0x01C81000, GICC 0x01C82000 | — | used |
| SMHC0 (microSD) | 0x01C0F000 | 60 | `sun50i-h5-mmc`; used |
| SMHC1 (SDIO, the Wi-Fi) | 0x01C10000 | 61 | `sun50i-h5-mmc`; used |
| SMHC2 (eMMC) | 0x01C11000 | 62 | `sun50i-h5-emmc`, 8 lines; refused on `main` |
| SID | 0x01C14000 | — | |
| MUSB | 0x01C19000 | 71 | `dr_mode` peripheral; no driver |
| USB PHY | 0x01C19400 (0x2C); PMU 0–3 at 0x01C1A800, 0x01C1B800, 0x01C1C800, 0x01C1D800 | — | |
| HCI0 EHCI / OHCI | 0x01C1A000 / 0x01C1A400 | 72 / 73 | the micro-USB; used |
| HCI1 | 0x01C1B000 | 74 / 75 | on no socket; disabled |
| HCI2, HCI3 | 0x01C1C000, 0x01C1D000 | 76–79 | disabled in Linux's tree, enabled in the card's (the expansion board's sockets); used |
| DMA | 0x01C02000 | 50 | `sun8i-h3-dma`, 12 channels; used by `audio_gw` |
| CCU | 0x01C20000 (0x400) | — | |
| PIO | 0x01C20800 (0x400) | 11, 17, 23 | |
| Timer | 0x01C20C00 | — | |
| Watchdog | 0x01C20CA0 (0x20) | 25 | `sun6i-a31-wdt`; the kernel's |
| Codec | 0x01C22C00 (0x400) | 29 | `sun8i-h3-codec`; used |
| THS | 0x01C25000 | 31 | not driven |
| UART0–3 | 0x01C28000, +0x400, +0x800, +0xC00 | 0–3 | UART0 the console; UART1 the Bluetooth part |
| TWI0–2 | 0x01C2AC00, 0x01C2B000, 0x01C2B400 | 6–8 | all disabled |
| SPI0, SPI1 | 0x01C68000, 0x01C69000 | 65, 66 | disabled |
| DE2 | 0x01000000 (clocks), 0x01100000 (mixer 0) | — | [display file](allwinner-de2-de33-hdmi.md) |
| TCON TV | 0x01C0C000 | 86 | |
| HDMI, HDMI PHY | 0x01EE0000, 0x01EF0000 | — | |
| RTC | 0x01F00000 (0x400) | — | used |
| R_INTC | 0x01F00C00 | — | |
| R_CCU / R_PRCM | 0x01F01400 | — | |
| Codec's analog part | 0x01F015C0 (4 bytes) | — | in the PRCM page |
| R_CIR | 0x01F02000 | 37 | used |
| R_I2C, R_UART | 0x01F02400, 0x01F02800 | — | disabled |
| R_PIO | 0x01F02C00 | — | |

- **The tree names nothing at 0x01F01000**, the A64's R_WDOG, which TF-A's `sun50i_a64` platform uses for its reset. *source* (a parse of the dtb).
- **Shared pages:** 0x01C20000 holds the CCU, the PIO, the timer and the watchdog (never lent); 0x01C28000 holds UART0–3; 0x01F00000 holds the RTC and the R_INTC; 0x01F01000 holds the R_PRCM and the codec's analog part (never lent; `init` writes it); 0x01F02000 holds R_CIR, R_I2C, R_UART and R_PIO; each HCIn page holds the EHCI at +0, the OHCI at +0x400 and PMUn at +0x800. The kernel's line: `DEVICE TREE: 42 DEVICE NODES TO LEND, 22 OF THEM SHARING A PAGE`. *board*, main, 2026-12-13.
- The PHY node has five ranges and the kernel's node record keeps four (`NODE_REGS`), so PMU3 is not in `init`'s table and HCI3's page shows only OHCI3 as its sharer. *source* (code), [100004-MOB-0019](../issues/100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md).

## What U-Boot leaves in the CCU

Read at U-Boot's prompt on a `fast-test` afb3a8e54 card, 2026-11-30, firmware before HCI2/HCI3 were enabled (*board*, MOB-0018, MOB-0019); and old values in the kernel's `REGISTER` lines on `main`, 2026-12-13.

| Register | Value | Meaning |
|---|---|---|
| BUS_CLK_GATING 0x060 / 0x064 / 0x068 / 0x06C | 0x11004740 / 0x00001809 / 0x00000020 / 0x00010000 | EHCI0, OHCI0 open; EHCI2/3, OHCI2/3 closed; UART1 (0x06C bit 17), TWI0 (0x06C bit 0) and THS (0x068 bit 8) closed |
| BUS_SOFT_RST 0x2C0 / 0x2C4 / 0x2C8 / 0x2CC | 0x11004740 / 0x00001C09 / 0 / 0 | the same blocks out of reset |
| 0x060 and 0x2C0, read again on 2026-12-13 | 0xDD004740 | the DMA engine's gate (bit 6) and reset already open |
| PLL_AUDIO 0x008 | 0x00035514 | its reset value: N 86, M 21, P 4, off |
| SMHC1_CLK 0x08C | 0x8002000E after U-Boot's boot path | OSC24M /4 /15: 400 kHz, a 200 kHz card clock ([below](#mmc1-the-wi-fis-sdio-host)) |
| PLL_VIDEO 0x010, PLL_DE 0x048 | 0x91000900, 0x91002301 | 240 MHz, 432 MHz, locked ([display file](allwinner-de2-de33-hdmi.md)) |
| AC_DIG_CLK 0x140 | 0 | the codec's clock off |

- U-Boot opens neither the codec (PLL_AUDIO off, its gate and reset closed) nor the IR receiver (R_PRCM +0x54 = 0, +0xB0 bit 1 = 0); it does open the DMA engine. *board*, 2026-12-13 ([100004-DRV-0123](../issues/100004-DRV-0123-the-h5s-audio-codec.md), [100004-DRV-0124](../issues/100004-DRV-0124-the-h5s-ir-receiver.md)).
- APB2_CFG (0x058) must give UART1 the 24 MHz oscillator undivided; it has not been read on the board. UART0 runs at 24 MHz by `bdinfo`.

## Memory as the firmware leaves it

`physmap` on a `fast-test` afb3a8e54 card with a monitor, 2026-11-30 (*board*, [100004-KRN-0301](../issues/100004-KRN-0301-boot-services-memory-joins-the-frame-pool.md)):
- free RAM 0x40000000–0x53AF8FFF (322 532 KiB); no reserved range at the start of DRAM (the Zero 3 has one for TF-A);
- the loader's data, about 83 MiB, with the kernel's 64 MiB arena at 0x53B4A000;
- 44 KiB "ACPI reclaim" at 0x58EDC000, where U-Boot puts the tree (`DEVICE TREE AT 0x58edc000, 32768 BYTES, VERSION 17`);
- boot-services code of 16 472 KiB at 0x58F3D000 and 65 584 KiB at 0x59F54000;
- at the top: 576 KiB of boot-services code at 0x5DF70000, U-Boot's frame buffer reserved at 0x5E000000 (14 400 KiB), 18 368 KiB at 0x5EE10000. Without a monitor the top is one range of 33 344 KiB.
- **So KRN-0301 takes 100 424 KiB with a monitor, 115 400 KiB without:** the frame buffer splits the top range, and its 576 KiB piece is under the kernel's 2 MiB minimum range. *board* (main 7ffb81e37: `FRAMES: 100424 KIB MORE…`), arithmetic *guess* checked against the sums.
- U-Boot's USB schedules live in its boot-services memory (OHCI HCCA at 0x59F54C00, EHCI lists near 0x59F56000), which is why the kernel stops its controllers before that memory joins the pool ([100004-KRN-0307](../issues/100004-KRN-0307-the-firmwares-usb-stopped-before-its-memory-joins-the-pool.md)). *board*.
- **DMA is not coherent:** the tree names no `dma-coherent`, and the kernel maps DMA regions Normal non-cacheable (`DMA: NOT COHERENT (NO dma-coherent IN THE TREE): DMA REGIONS MAPPED UNCACHED`). *board*, main ([100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done)). The loader allocates the arena below 4 GiB, so every DMA region is below 4 GiB. *source* (code).

## Timer and processor

- [Boot 117](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#boot-117-on-2026-12-29),
  release 202612291559 on the bench H5, hw0117.txt SHA-256
  `f4477c3b62602fb9c6c708bc38882ed77617a38578e93960e7bca20b23dea049`.
  Four of four CPUs started. The reported CPU (MPIDR 0x80000000) has
  MIDR 0x410fd034 (Cortex-A53 r0p4), REVIDR 0x180 (bit 8 set) and
  CTR_EL0 0x84448004 (IDC clear). The build's check_a53.py reported no
  843419 sequence in 151 AArch64 programs. No inference for an H618.

- Generic counter at 24.000 MHz, the virtual timer on PPI 27; no counter erratum (that is the A64's). *board*, main, `check`.
- `SHA256H` present; no RNDR; no PAN, so the kernel prints `PROTECTION: PXN`. *board*, main.

## Pins

- **PL10** (R_PIO, gpio 234): the green power LED. **PA17** (gpio 17, `orangepi:red:status`): the red status LED. **PA9** (gpio 9): the AP6212's WL_REG_ON. The card's U-Boot runs `gpio set PL10; gpio set PA17; gpio set PA9; usb start` at preboot, and each prints `value is 1`. *board*, 2026-11-30 and 2026-12-13 ([100004-MOB-0014](../issues-done/100004-MOB-0014-the-cards-u-boot-lights-the-status-led.done), [100004-MOB-0017](../issues-done/100004-MOB-0017-h5-wl-reg-on-at-preboot.done)).
- The kernel makes PA17 an output and flips its bit in DAT (+0x10) every second from the boot CPU's tick: `STATUS LED: PIN 17 OF THE PORT AT 0x1c20800, FLIPPED EVERY SECOND`. It reads the port and writes it back, so PA9's level is kept. *board*, main; [100004-PRT-0019](../issues/100004-PRT-0019-the-status-led-blinks-with-the-tick.md).
- **Port A also holds** PA9, TWI0's PA11/PA12, SPI1's PA13–PA16 (shared with UART3) and UART2's PA0/PA1. Since [100004-KRN-0367](../issues/100004-KRN-0367-node-update-in-the-status-leds-bank.md) the kernel refuses a `NODE_UPDATE` only of the LED's own bits and of DAT, so `init` can set those pins' functions but cannot drive any of port A's outputs. *source* (code), *host*.
- **PL11** is the only pin with S_CIR_RX (function 2 in PL_CFG1 bits 14:12; reset value 7). As the firmware leaves R_PIO: PL_CFG1 0x00007177 (PL8, PL9, PL11 disabled; PL10 an output), PL_PULL0 0x00000005. *board*, main.
- No `.pins` table for the H5 exists in `hwdocs/socs/`. A per-pin layout (bank 0x24, DAT +0x10, PULL +0x1C; EINT at 0x200 + 0x20 per bank; the H5's function field 3 bits wide, the H616's 4) is on the unlanded branch `claude/100004-MOB-0036-sunxi-pins`. *branch*.

## mmc1: the Wi-Fi's SDIO host

- mmc1 is `mmc@1c10000`, 4 lines, non-removable, pins PG0–PG5 pulled up; its child `brcm,bcm4329-fmac` is not a CPU bus device, so `init` starts `bcm_fmac` on the second `-h5-mmc` node with its registers and a VFS reader, no interrupt, no DMA ([100004-KRN-0306](../issues-done/100004-KRN-0306-init-starts-bcm-fmac-on-the-h5s-mmc1.done)). *source*, *main*.
- **SMHC1_CLK_REG (CCU +0x08C):** gate bit 31; source bits 25:24 (OSC24M, PLL_PERIPH0(2X), PLL_PERIPH1(2X)); N bits 17:16; M bits 3:0. The card clock is the module clock / 2 at divider 0. *source* (the manual, 4.3.4.22; U-Boot's comment on the fixed post-divider).
- **U-Boot's prompt** reads 0x80000000 (24 MHz for its probe), but **its EFI boot path initialises mmc1 again** (`Card did not respond to voltage select! : -110`) and leaves **0x8002000E**: a 400 kHz module clock, a card clock timed at 199 584–200 396 Hz. A value written at the prompt does not survive the boot path, so `init` must set the clock after U-Boot. *board*, 2026-11-30, 2026-12-02, 2026-12-13 ([100004-KRN-0310](../issues-done/100004-KRN-0310-init-sets-the-h5s-mmc1-module-clock.done)).
- **`init` writes** mask 0x8303000F, value **0x8100000B**: PLL_PERIPH0(2X) /1 /12 = 100 MHz, a 50 MHz card clock at divider 0. Seen: `PLATFORM NODE 18 (allwinner,sun50i-h5-ccu) REGISTER +0x8C: 0x8002000E -> 0x8100000B`; the card clock timed at 50.22–50.51 MHz. The driver then identifies at divider 79 (about 316 kHz) and runs at divider 2 (12.5 MHz). *board*, main. A fallback, 0x8101000E (20 MHz), is untested.
- **Effect:** the firmware's download and read-back took 10.7 s at 200 kHz; the whole bring-up takes 490–519 ms at 12.5 MHz. *board*.
- SAMP_DL calibration, which the manual (5.3.5.43) calls "generally necessary" after a clock change, has never been done, and 12.5 MHz works. *board*. The SMHC's own quirks: [allwinner-common-blocks.md](allwinner-common-blocks.md#smhc-the-mmc-controller).

## Audio codec

**Sources:** the manual, chapters 4.3.4, 4.11 and 8.1; Linux v6.12's `sun8i-adda-pr-regmap.c`, `sun8i-codec-analog.c`, `sun6i-dma.c` as cross-checks; `audio_gw/src/sunxi_codec.rs`, `sunxi_dma.rs`, `common/sunxi_codec_setup.rs`; [100004-DRV-0123](../issues/100004-DRV-0123-the-h5s-audio-codec.md), [100004-KRN-0316](../issues/100004-KRN-0316-init-opens-the-h5s-codec-for-audio-gw.md).

- **Nodes:** `codec@1c22c00` is `allwinner,sun8i-h3-codec` (the H5 has no codec compatible of its own), 1 KiB, SPI 29, DMA request 15 for both directions, disabled in the board's tree and enabled in the card's ([100004-MOB-0020](../issues-done/100004-MOB-0020-the-zero-plus2s-codec-and-ir-in-the-tree.done)). Its page 0x01C22000 holds only disabled I2S blocks besides, so it is lent alone. The analog part, `codec-analog@1f015c0`, sits in the PRCM's page and is written by `init`.
- **The analog registers** are 25 8-bit registers behind AC_PR_CFG: reset bit 28 (1 = deasserted), write bit 24, address 20:16, data in 15:8, data out 7:0. `init` writes each in three masked steps and checks the read-back. *source*.
- **What `init` writes** (0x01=0x02, 0x02=0x02, 0x03=0xF0, 0x09=0xF8, 0x0A=0x4C, 0x07=0x84, 0x0B=0x4C, 0x0C=0x40, 0x0D=0x40, 0x0F=0xC3): line-out from both DACs at 0 dB, MBIAS on, MIC1's boost at its reset 33 dB, MIC1 into both ADCs, the ADC gain 0 dB. **All ten read back as written.** Before them, on a warm restart, the registers held their reset values (for example 0x0B=0x14, 0x0A=0x40), so a restart resets the analog part (*guess* on the cause). *board*, 2026-12-13 (main 7ffb81e37; the first lines only in the console capture of bench 84be2b313).
- **CCU writes, seen:** PLL_AUDIO +0x008 0x00035514 → 0x80035514, locked at the first read (0x90035514); AC_DIG_CLK +0x140 0 → 0x80000000; the codec's reset +0x2D0 bit 0 and gate +0x068 bit 0 opened. The lock is read up to 10 times 1 ms apart; on a restart the DMA engine's and the codec's resets are asserted first. *board*, main.
- **Rate:** PLL_AUDIO = 24 MHz × N / (M × P), the 8X output within 20–200 MHz. The reset factors give 24.5714 MHz, **186 ppm under** 512 × 48 kHz (8X at 196.6 MHz); N 79 gives the 44.1 kHz family 344 ppm under. Exactly 24.576 MHz would need an 8X output above the limit or sigma-delta, which Linux uses at patterns the manual does not describe; the driver does not. The gateway runs 48 kHz only. *source*, arithmetic.
- **Digital part:** DAC_DPC 0x00, DAC_FIFOC 0x04 (16-bit from TXDATA[15:0], trigger 0x40), DAC_FIFOS 0x08, ADC_FIFOC 0x10 (trigger 7), ADC_FIFOS 0x14, ADC_RXDATA 0x18, DAC_TXDATA 0x20. The TX FIFO holds 128 words (1.33 ms at 48 kHz), the RX FIFO 32 (0.33 ms): too short to feed from a process, hence DMA. *source*.
- **DMA engine:** per channel at 0x100 + n×0x40 (EN, DESC_ADDR, CUR_SRC, CUR_DEST); a descriptor of six words; DRQ 15 the codec, 1 SDRAM. Channel 0 plays (linear to TXDATA in IO mode, 16-bit, bursts of 8), channel 1 captures (bursts of 4), each a circular list. AUTO_GATE bit 2 set as Linux does for the H3; the model gives it no effect, so it is untested. The region: 32 × 4 KiB to play, 16 to capture and one page of lists, in 200 KiB below 4 GiB, uncached. No interrupt: polled every 20 ms. The engine can reach all of memory and the H5 has no IOMMU, so it joins the memory TCB. *source*, *main*.
- **The secure bit:** the gateway would log `DMA CHANNELS 0 AND 1 ARE SECURE`; it never did, so TF-A v2.15.0 leaves them non-secure. *board*.
- **Levels:** line-out 31 steps of 1.5 dB (0xF8 = 0 dB); the digital volume in steps of −1.16 dB, which `audio.wit`'s ranges cannot express; MIC boost 0 or 24–42 dB. `audio.wit`'s levels are scaled samples; the analog levels change only at start (only `init` writes the PRCM page). *source*, *main*.
- **Heard:** on release 202612080506 (codex branch 3d5312f92, its audio code the same as `main`'s), tones heard and `listen 5` (240 000 frames, peak 32768, RMS 1259, no overflow) replayed intelligibly; `beep left` came out on the right and `beep right` on the left through speakers whose wiring was not checked ([issues-audit/2026-12-08-h5-audio-listening-audit.md](../issues-audit/2026-12-08-h5-audio-listening-audit.md)). The "boost off" there is `audio.wit`'s; the hardware boost was 33 dB.
- **Negative result:** the "pulsing" was `beep`'s, not the codec's: a 100 ms block of 19 200 bytes went out as 16 384 + 2 816 bytes, and the codec's back end pads the tail to a 4 KiB buffer, so 6.667 ms of silence followed every block. Fixed in `beep` ([100004-APP-0165](../issues/100004-APP-0165-beep-plays-its-notes-as-one-stream.md)); not heard again on the board. *host* (QEMU HDA shows the same gaps).
- **Negative result:** the first start on the board (2026-12-03, a bench build) refused with `ITS REGISTERS AT 0x1c22c00 ARE NOT IN THE PAGES LENT`: the gateway read the lent page's address from CAP_INFO, which is 0 for MMIO by design; it now takes the offset from `reg=` (4c2216c66).

## CIR receiver

**Sources:** the manual, 9.4; U-Boot's `clk_a31_r.c` and Linux v6.12's `ccu-sun8i-r.c` for the R_PRCM bits (the manual does not describe them); `sunxi_ir/src/cir.rs`, `decode.rs`; [100004-DRV-0124](../issues/100004-DRV-0124-the-h5s-ir-receiver.md), [100004-KRN-0317](../issues/100004-KRN-0317-init-starts-sunxi-ir-on-the-h5s-cir.md).

- R_CIR-RX at 0x01F02000, SPI 37; the tree's compatible is only `allwinner,sun6i-a31-ir` (no `sun50i-h5-ir` exists). U-Boot has no driver for it. Its page holds R_PIO too, so it is lent whole with R_PIO's registers (`NODE 32 (allwinner,sun6i-a31-ir) LENT WITH ITS PAGES AT 0x1F02000, NODE 33'S REGISTERS (allwinner,sun8i-h3-r-pinctrl) IN THEM`): the driver could change PL0–PL11. *board*, main.
- **R_PRCM:** +0xB0 bit 1 the reset, +0x28 bit 1 the bus gate, +0x54 the module clock (source 25:24, 1 = 24 MHz; P 17:16; M 3:0; gate bit 31). Seen: +0xB0 0 → 0x2; +0x28 0x81 → 0x83; +0x54 0 → 0x01000002 → 0x81000002, read back and passed as `clock=` (24 MHz / 3 = **8 MHz**). PL11 to function 2 (PL_CFG1 0x00007177 → 0x00002177) and pulled up (PL_PULL0 0x5 → 0x00400005). *board*, main.
- **Registers:** CTL 0x00 (mode 5:4 = 11, RXEN bit 1, GEN bit 0), RXCTL 0x10 (RPPI bit 2: the input inverted), RXFIFO 0x20, RXINT 0x2C, RXSTA 0x30 (count 14:8), CONFIG 0x34. The FIFO holds 64 bytes, each a level (bit 7) and a run length − 1 in samples (6:0). *source*.
- **Settings:** a sample every 8 µs (8 MHz / 64); NTHR 1; ITHR 19, so a packet ends after 20 480 µs of silence. Seen: `RECEIVING; IR CLOCK 8000000 HZ …, A SAMPLE EACH 8000 NS, A PACKET ENDS AFTER 20480 US; POLLED EVERY 10 MS; NEC, RC-5 AND RC-6`. *board*, main.
- **ATHC is ambiguous in the manual** (the field says samples, its formula units of 128 samples); NEC decodes either way; RC-5 was not tried on the board. *source*.
- **Received:** fourteen NECX codes at address 0x00EF from a multicolour LED-strip controller's remote (commands 0x00, 01, 04, 05, 06, 08, 09, 0A, 0C, 0D, 0E, 10, 12, 16). *board*, release 202612071704 (branch 541283cda), 2026-12-07. The receiver's wiring to PL11 is inferred from the frames, not read from a schematic.

## RTC

**Sources:** the manual, 4.8 and table 10-6; `rtc/src/sunxi.rs`; [100004-MOB-0016](../issues/100004-MOB-0016-the-boards-clock-so-their-updates-apply.md), [100004-MOB-0021](../issues-done/100004-MOB-0021-the-boards-rtc-keeps-time.done), [100004-KRN-0312](../issues-done/100004-KRN-0312-init-starts-rtc-on-the-boards-rtc-or-with-a-clock-in-memory.done).

- `allwinner,sun50i-h5-rtc` at 0x01F00000 (0x400); its page holds the R_INTC too, and `rtc` touches only 0x000–0x014 and 0x11C.
- **Registers:** LOSC_CTRL 0x00 (power-on 0x4000; key 0x16AA in 31:16 to write bit 0; LOSC_AUTO_SWT_EN bit 14; access bits 9:7; LOSC_SRC_SEL bit 0: 0 the internal 16 MHz RC /32/N, 1 the 32 768 Hz crystal), LOSC_AUTO_SWT_STA 0x04, INTOSC_CLK_PRESCAL 0x08 (N − 1, 0xF at power-on), YY_MM_DD 0x10 (day 4:0, month 11:8, year 21:16, LEAP bit 22), HH_MM_SS 0x14 (weekday 31:29), GP_DATA_REG7 0x11C (0 at power-on, kept while RTC-VIO is above 1.0 V). The counters are undefined at power-on. The H5 has no calibration of its RC. *source*; power-on LOSC_CTRL 0x00004000 and N − 1 = 15 *board* (2026-11-30).
- **The year is 6 bits; MIND counts it from 2000** (2000–2063). The manual names no base; Linux's driver counts from 1970, so a clock one of them set reads 30 years off in the other. The hardware never changes LEAP: `rtc` writes it at each set and again for the year read, before 29 February. *source*, *main*, *host*.
- **No battery on RTC-VIO:** the time is lost at power-off and kept across a restart. Until a set writes the mark 0x4D494E44 to GP_DATA_REG7, every reading is none. *main*.
- **The board has the 32 768 Hz crystal, and it runs:** `ITS 32 KHZ FROM THE 32768 HZ CRYSTAL, SELECTED NOW: A SECOND OF ITS COUNTER TOOK 1000 MS OF THE SYSTEM'S` (2026-11-30, a replaced `rtc`; 2026-12-02 after a power-on, the card's own), and `… AS AN EARLIER START SELECTED IT` on the observed warm boots (main, 2026-12-13 and boot 117, 2026-12-29). The selection: LOSC_SRC_SEL 1 under the key with the auto switch on, taken only if SRC_SEL_STA says the crystal is in use and a counter second measures 970–1030 ms. *board*.
- **Its rate:** `timed`'s per-minute corrections drifted from −301 to −243 ms over about 55 min (2026-12-03, a bench build before NET-0107): about **15 ppm**, within the manual's ±40 ppm for the crystal. The constant phase differs per boot. *board* (bench archive), arithmetic.
- Neither U-Boot v2026.10 nor TF-A v2.15.0 writes the RTC. *source*, *board* (the power-on values).

## UART1, TWI0, SPI1, THS

- **UART1** (the AP6212's Bluetooth): 0x01C28400, SPI 1, PG6–PG9 function 2. Opening it: gate 0x06C bit 17, reset 0x2D8 bit 17, PG_CFG0 top byte and PG_CFG1 bottom byte 0x22, pull-ups on PG7 and PG9; FCR 0x87, MCR 0x22. At 24 MHz, 115 200 baud uses divisor 13 (+0.16 %), 1.5 Mbaud divisor 1; 3 Mbaud is out of reach. In `main` ([100004-KRN-0378](../issues/100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md)); not run on the board. *source*, *main*.
- **TWI0** (header pins 3 and 5, PA12/PA11): disabled in Linux's tree and in the card's. `init`'s profile opens 0x06C bit 0 and 0x2D8 bit 0, sets PA11/PA12 to function 2 with pull-ups, 100 kHz; without the node it logs `TWI0 IS NOT OKAY IN THE TREE (U-BOOT'S tree-enable LACKS i2c0)`. The firmware enabling it (`f7111a26…`, 761 277 bytes) is pinned, not on the card ([100004-MOB-0006](../issues/100004-MOB-0006-i2c-and-the-h5s-sensors.md), [100004-KRN-0366](../issues/100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)). [Boot 118](gy-521.md#one-boot-with-an-empty-header) ran the 100 kHz scan with the node enabled in RAM. Both lines idle high, no device attached.
- **SPI1:** 0x01C69000, SPI 66, disabled; PA13–PA16 shared with UART3. Nothing made ([100004-MOB-0035](../issues/100004-MOB-0035-spi-on-the-boards-and-the-zero-3s-nor-read-only.md)).
- **THS:** 0x01C25000, SPI 31; calibration at SID +0x234; CTRL0 = 479, CTRL2 = 479 << 16 | 3, data at +0x80 (CPU) and +0x84 (GPU); `init` would open CCU +0x068 bit 8, THS_CLK +0x074 and reset +0x2D0 bit 8. *source* (Linux v6.12's `sun8i_thermal.c`, message `ALL/2026-12-13T1002Z-MOB-the-h5s-thermal-sensor-for-sunxi-ths-and-krn-0371.md`). Nothing in `main`.

## Negative results

- **PSCI `SYSTEM_RESET` alone never came back** on the H5: twice, 75 s of silence and dark LEDs (2026-11-29, `fast-test` 537fa428e). TF-A's `sun50i_a64` reset path could not be isolated (U-Boot has no `smc` command). U-Boot's own `reset` through the watchdog came back in 0.7 s. The kernel now arms the A31 watchdog at 0.5 s before the call ([100004-PRT-0020](../issues-done/100004-PRT-0020-the-watchdog-backs-a-reboot.done)); the SPL then comes 0.56 s after `REBOOT VIA PSCI`. *board*.
- **No QEMU stand-in:** QEMU's Allwinner machines are 32-bit and `virt` has none of these blocks; the codec, CIR, SMHC and EHCI have host models only.

## Open

- The CPU's and the DRAM's clocks have never been read on the H5.
- Which expansion socket is HCI2 and which HCI3; BT_REG_ON's pin.
- What the codec's analog part does with the speakers' left and right (a controlled check).
