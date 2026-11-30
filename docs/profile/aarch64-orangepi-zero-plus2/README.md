# Platform profile `aarch64/OrangePi-ZeroPlus2-0` — a skeleton, nothing tested

**Version:** 0.1 (2026-11-26), a skeleton · **Issue:** [100004-MOB-0013](../../../issues/100004-MOB-0013-the-boards-profiles-as-skeletons.md) · **Main task:** [100004](../../../issues/100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** [v1.6](../../../constitution/EN/MIND_CORE_Constitution_v1.6.md), stage 0 · **Roadmap:** track H

**No MIND Core has run on this board yet.** This profile is the place where what MIND Core is, guarantees and does not claim on the Orange Pi Zero Plus 2 H5 will be stated (MC-12.1, MC-12.3). Today every statement below is **not tested**: it was read in a source named beside it, or in this repository's code, and has not been seen on the board. A line changes to tested only with a run on the board named in [evidence.md](evidence.md), with its configuration (the board's revision, the card, U-Boot's and TF-A's versions, the adapter, the host).
- **Evidence from QEMU does not carry over.** The runs of [`aarch64/QEMU-virt-0`](../aarch64/README.md), including `virt` under U-Boot's UEFI with four Cortex-A53, are evidence for QEMU only (MC-12.1).
- **Where this profile says nothing, it claims nothing.** It is not a list of differences from QEMU `virt` that inherits the rest.

| Document | Content |
|---|---|
| [tcb.md](tcb.md) | The trusted computing base as the code and the firmware make it here: not tested |
| [threat-model.md](threat-model.md) | What differs from `aarch64/QEMU-virt-0`'s threat and fault model on a bench board |
| [evidence.md](evidence.md) | Which run on the board supports which statement: none yet |

## The machine

| | What | Read in | Status |
|---|---|---|---|
| Board | Orange Pi Zero Plus 2 H5, v1.0 | the maintainer's handoff ([100004](../../../issues/100004-two-allwinner-boards-before-the-phone.md)) | not checked on the board |
| SoC, cores | Allwinner H5 (`sun50i-h5`), 4 × Cortex-A53: no PAN, no RNDR | [scripts/boards.toml](../../../scripts/boards.toml); the ARMv8.0 core | not tested |
| Memory | 512 MiB DDR3 at 0x40000000, taken from the UEFI map; the tree has no `/memory` node, U-Boot adds one | the handoff; [100004-PRT-0013](../../../issues-done/100004-PRT-0013-the-allwinner-boards-trees.done) | not tested |
| Firmware | U-Boot v2026.10 and TF-A v2.15.0's BL31, on the card at 8 KiB; no network boot, the countdown stopped only by `stop` | `scripts/boards.toml`, `scripts/board_uboot.sh` ([100004-MOB-0001](../../../issues/100004-MOB-0001-the-boards-sd-card.md)) | built, two builds the same bytes; not booted |
| Boot | U-Boot's UEFI starts `BOOTAA64.EFI` from the card's ESP, at EL2; the kernel goes on at EL1 (100004-PRT-0014) | U-Boot's and TF-A's sources; [100004-MOB-0002](../../../issues/100004-MOB-0002-the-first-boot-on-the-h5.md) | not tested |
| Device tree | U-Boot's own `sun50i-h5-orangepi-zero-plus2`, installed as the EFI device tree | the defconfig at the tag | not seen; the host tests read Linux v6.12's tree of that name |
| Interrupts | GIC-400 (GICv2), distributor 0x01C81000, CPU interface 0x01C82000 | `tests/fdt_host.rs` on Linux's tree | host test of the tree only |
| Timer | the virtual timer, PPI 11 (line 27); no counter erratum | the same | host test of the tree only |
| CPUs, reset | four, started through PSCI by SMC (TF-A); `SYSTEM_RESET` for `reboot` | the same | host test of the tree only |
| Console | UART0, a DesignWare 16550 at 0x01C28000 (shift 2, width 4), 115200, the 3-pin debug header; UART1 (Bluetooth) shares its page, so the shell's line is the kernel's byte channel (100000-KRN-0222) | `tests/fdt_host.rs`, `tests/nodes_host.rs` | host tests only; the shell's console on a 16550 never run (100000-PRT-0010) |
| Watchdog | the A31's, the kernel's own (100004-PRT-0015); before a reboot armed at 0.5 s, in case the firmware's reset does not come back (100004-PRT-0020) | the kernel's code; `tests/sunxi_watchdog_host.rs`; MOB's reboots of 2026-11-29 | a reboot on command came back (MOB, `fast-test` 79e8ff7acd); a reset by the 16 s expiry not tested |
| Status LED | the red one on `PA17`, by its label `orangepi:red:status`, made an output and flipped every second by the boot CPU's tick (100004-PRT-0019); the pin controller's port is the kernel's | `tests/fdt_host.rs` | not seen on the board |
| Wi-Fi module's power | `PA9`, the AP6212's WL_REG_ON (the Network row's Wi-Fi), set high by the card's U-Boot at its preboot, after the two LEDs and before its own `usb start` (100004-MOB-0017): the tree's `wifi_pwrseq` (`mmc-pwrseq-simple`, `reset-gpios` active low, then `post-power-on-delay-ms` 200, inside U-Boot's 2 s countdown). Nothing in MIND Core drives it: the kernel's flip of the status LED on the same port reads the port's data register and writes it back, PA9's bit kept; the kernel's own path from `mmc-pwrseq` waits for 100004-KRN-0305's masked write | U-Boot's `sun50i-h5-orangepi-zero-plus2.dts` at the tag; `scripts/boards.toml`, `scripts/board_uboot.sh`; `kernel/src/arch/aarch64/watchdog.rs` | built, two builds the same bytes; the module answered on mmc1 on 2026-11-30, so it was powered ([evidence.md](evidence.md)); the pin's level not measured |
| Storage after the loader | none yet shown: the card slot's driver, `sunxi_mmc` (100004-MOB-0005; mmc0's FIFO by the CPU, polled), is started by `init` before `vfs_server` with mmc0's node (100004-KRN-0299), read-only unless `link.conf` says `mmc-write`; no boot has read the card through it yet; the 8 GB eMMC's controller it refuses, its sequence not written | the code; `tests/sunxi_mmc_host.rs` against a model | host tests only, and QEMU's `sunxi_mmc NOT STARTED: NO DEVICE`; not run on the board; `host.rs`'s write with its first word before the command (100004-MOB-0015) was run on mmc1 only |
| Network | none: no Ethernet on the board. The Wi-Fi (the AP6212's BCM43430A1 on mmc1's SDIO) has a driver, `bcm_fmac` (100004-MOB-0015): the chip brought up and its firmware's version and MAC address read, polled, no line, no DMA, the firmware and NVRAM fetched by `scripts/firmware/bcm43430.py`; it serves no interface yet. `init` starts it after `vfs_server` with mmc1's node and a reader of `data/firmware/` (100004-KRN-0306); the module's power, WL_REG_ON on PA9, is U-Boot's to set (MOB's preboot). mmc1's card clock is timed, 200 kHz undivided as U-Boot leaves it, so the firmware's download and read-back take 10.7 s. Bluetooth (UART1) not made | the code; `tests/sunxi_sdio_host.rs`, `tests/bcm_fmac_host.rs` against models; `tests/nodes_host.rs` for mmc1's node | phase 1 seen on the board on 2026-11-30 ([evidence.md](evidence.md)), with `bcm_fmac` replaced over the link: the card, the chip, the firmware read back, `ver` and the MAC address; a cold start with that driver, a scan, a join and data not tested |
| USB | EHCI and OHCI not driven (100004-DRV-0067) | the code | not made |
| Sound | The H5's codec (`allwinner,sun8i-h3-codec`), for the Orange Pi Zero interface board's line-out and microphone (MIC1): a back end of `audio_gw` (100004-DRV-0123, phase 1). Two channels of the DMA engine play and capture over rings in its DMA region, at 48 kHz on PLL_AUDIO's reset factors (186 ppm under), polled every 20 ms; levels as scaled samples. Not started: the board's tree leaves the codec's node disabled, `audio_gw` is not on the aarch64 image, and its clocks, resets and analog part are `init`'s writes, not made yet (KRN's and MOB's part) | the code; `tests/sunxi_codec_host.rs` against a model of the manual, and Linux's tree | host test only; nothing heard |
| Screen | U-Boot's graphics output only with an HDMI monitor whose EDID it reads, at boot: DE2's mixer 0, TCON0 and the DW-HDMI controller in the monitor's first detailed mode (up to 297 MHz), handed over as the loader's GOP; U-Boot's UEFI gives no EDID protocol, so the loader keeps that one mode. The tree's `simple-framebuffer` the kernel does not use; the frame buffer stays reserved, out of the frame pool. With no monitor the loader starts without a screen | U-Boot's sources (100004-MOB-0001); [100004-MOB-0018](../../../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done) | seen on the card of `fast-test` afb3a8e54 (not `main`), 2026-11-30: a Lenovo P24h-10 on HDMI, `GOP 0: 2560x1440 STRIDE 2560 BGR FB 0x000000005E000000`, `NO EDID`, the compositor's `SCREEN 2560X1440`, and MIND Core's shell prompt `MIND>` sharp on the monitor, the input held (the maintainer); U-Boot's display registers read at its prompt; other monitors and modes not tested |
| Calendar time | none: the tree names the SoC's RTC (`allwinner,sun50i-h5-rtc`), and `rtc` drives a PL031 only | Linux's tree; the code | not made |
| Entropy | no RNDR. The kernel's generator from the loader's seed (100000-KRN-0279): the seed file `MIND/RANDOM`, which `scripts/build_and_write.sh` writes on each card from Windows' generator and the loader renews before each use; `EFI_RNG_PROTOCOL` or `rng-seed` if U-Boot gives them. A card read by someone else gives them the seed. No seed: no device key, no TLS | `seed_check` in QEMU (`cortex-a72`) | not run on the board |

## The bench's components

> **A marked place, to be filled.** The maintainer (2026-11-26): «MOB будет делать работу на стенде - это не телефон, а плата разработки с добавленными компонентами». Which board the bench is built on, and each component added to it with its bus, are to be named in [issues-human, section 14](../../../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench). Each component then gets a row here, checked against the board's device tree, and stays "not tested" until a run.

| Component | Bus and address | Node in the device tree | Driver | Status |
|---|---|---|---|---|
| *to be named* | | | | |

## Conformance: what this board would change (none of it tested)

| Requirement | Status here | Why |
|---|---|---|
| MC-1.5 DMA boundary | not met, declared | The H5 has no IOMMU. No driver with DMA runs here yet; the MMC and USB drivers, and `audio_gw` with the DMA engine (any of whose 12 channels it could aim anywhere, 100004-DRV-0123), when they come, are in the TCB of every memory guarantee. The tree names no `dma-coherent`, so DMA regions are mapped uncached (100004-KRN-0304); not yet seen with a device on this board. |
| MC-6.4–6.9 a frozen machine | not tested | The A31's watchdog resets the board 16 s after the boot CPU's tick stops (100004-PRT-0015): read in the code, not seen here. |
| MC-9.1 the boot chain | not tested | The boot ROM, U-Boot's SPL, TF-A and U-Boot are not checked by our keys and are trusted as they are. Our loader checks the signed manifest and every image it loads, as on `virt`. |
| MC-10.5 side channels | not claimed | No PAN on the Cortex-A53: the boot line is to say `PROTECTION: PXN`. |
| MC-12.1 evidence | none | No run on this board. |

## Not yet

Everything above, run on the board: the first boot (100004-MOB-0002), Effector over UART0 (100004-MOB-0004), the MMC controller (100004-MOB-0005), the suites in 512 MiB (100004-MOB-0008). The steps of the first boot: [docs/boards/allwinner-first-boot.md](../../boards/allwinner-first-boot.md).
