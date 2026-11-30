# Platform profile `aarch64/OrangePi-Zero3-0` — a skeleton, nothing tested

**Version:** 0.1 (2026-11-26), a skeleton · **Issue:** [100004-MOB-0013](../../../issues/100004-MOB-0013-the-boards-profiles-as-skeletons.md) · **Main task:** [100004](../../../issues/100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** [v1.6](../../../constitution/EN/MIND_CORE_Constitution_v1.6.md), stage 0 · **Roadmap:** track H

**No MIND Core has run on this board yet.** This profile is the place where what MIND Core is, guarantees and does not claim on the Orange Pi Zero 3 (H618, 2 GiB) will be stated (MC-12.1, MC-12.3). Today every statement below is **not tested**: it was read in a source named beside it, or in this repository's code, and has not been seen on the board. A line changes to tested only with a run on the board named in [evidence.md](evidence.md), with its configuration (the board's revision, the card, U-Boot's and TF-A's versions, the adapter, the host).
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
| Board | Orange Pi Zero 3, 2 GB | the maintainer's handoff ([100004](../../../issues/100004-two-allwinner-boards-before-the-phone.md)) | not checked on the board |
| SoC, cores | Allwinner H618 (the `sun50i-h616` family), 4 × Cortex-A53: no PAN, no RNDR | [scripts/boards.toml](../../../scripts/boards.toml); the ARMv8.0 core | not tested |
| Memory | 2 GiB LPDDR4 at 0x40000000, taken from the UEFI map; TF-A keeps 0x40000000 to 0x4003FFFF; the tree has no `/memory` node, U-Boot adds one | the handoff; TF-A's sources (100004-MOB-0001); [100004-PRT-0013](../../../issues-done/100004-PRT-0013-the-allwinner-boards-trees.done) | not tested |
| Firmware | U-Boot v2026.10 and TF-A v2.15.0's BL31, on the card at 8 KiB; no network boot, the countdown stopped only by `stop` | `scripts/boards.toml`, `scripts/board_uboot.sh` ([100004-MOB-0001](../../../issues/100004-MOB-0001-the-boards-sd-card.md)); U-Boot's SPL sets the AXP313a's DRAM rail (1.1 V) before the DRAM | built, two builds the same bytes; not booted |
| Boot | U-Boot's UEFI starts `BOOTAA64.EFI` from the card's ESP, at EL2; the kernel goes on at EL1 (100004-PRT-0014) | U-Boot's and TF-A's sources; [100004-MOB-0003](../../../issues/100004-MOB-0003-the-first-boot-on-the-h618.md) | not tested |
| Device tree | `allwinner/sun50i-h618-orangepi-zero3`, U-Boot's copy of Linux's tree, installed as the EFI device tree | the defconfig at the tag | not seen; the host tests read Linux v6.12's tree of that name |
| Interrupts | GIC-400 (GICv2), distributor 0x03021000, CPU interface 0x03022000 | `tests/fdt_host.rs` on Linux's tree | host test of the tree only |
| Timer | the virtual timer, PPI 11 (line 27); no counter erratum | the same | host test of the tree only |
| CPUs, reset | four, started through PSCI by SMC (TF-A); `SYSTEM_RESET` for `reboot` | the same | host test of the tree only |
| Console | UART0, a DesignWare 16550 at 0x05000000 (shift 2, width 4), 115200, the 3-pin debug header; UART1 to UART5 share its page and are disabled; `init` lends a console's node only when it is a PL011, so the shell's line is the kernel's byte channel (100000-KRN-0222) | `tests/fdt_host.rs`, `tests/nodes_host.rs` | host tests only; the shell's console on a 16550 never run (100000-PRT-0010) |
| Watchdog | the A31's, the kernel's own (100004-PRT-0015); before a reboot armed at 0.5 s, in case the firmware's reset does not come back (100004-PRT-0020) | the kernel's code; `tests/sunxi_watchdog_host.rs`; MOB's reboots of 2026-11-29 | a reboot on command came back (MOB, `fast-test` 79e8ff7acd); a reset by the 16 s expiry not tested |
| Status LED | the green one on `PC13`, the tree's `gpio-leds` status LED, flipped every second by the boot CPU's tick (100004-PRT-0019); the pin controller's port is the kernel's | `tests/fdt_host.rs`; QEMU's `headless_board_check` on a stand-in controller | not seen on the board |
| No screen | the loader starts without one; `init` leaves the compositor out (100004-KRN-0297) | QEMU's `headless_board_check` | not seen on the board |
| Storage after the loader | none yet shown: the card slot's driver, `sunxi_mmc` (100004-MOB-0005; the SMHC0's FIFO by the CPU, polled), is started by `init` before `vfs_server` with the SD slot's node (100004-KRN-0299), read-only unless `link.conf` says `mmc-write`; no boot has read the card through it yet; the board has no eMMC, and its SPI NOR flash is not driven | the code; the defconfig; `tests/sunxi_mmc_host.rs` against a model | host tests only, and QEMU's `sunxi_mmc NOT STARTED: NO DEVICE`; not run on the board |
| Network | the Gigabit Ethernet's driver, `sun8i_emac` (100004-DRV-0120: EMAC0 and its RGMII PHY through clause 22, both DMA lists, polled), started by `init` before `netstack` (100004-KRN-0305). Beforehand `init` reads the EMAC node from the tree's copy (`PLATFORM_DEVICE_TREE`): the PHY's address, `phy-mode`, the delays and `local-mac-address`. It then opens the bus gate and reset, the 25 MHz on PI16, the PI pins and the syscon's EMAC clock register by the kernel's masked writes (`NODE_UPDATE`), each logged, as this card's U-Boot is built without network (`CONFIG_NO_NET`). The DMA region is the arena's, below 4 GiB, and uncached (100004-KRN-0304). A restart asserts the EMAC's reset first | `tests/nodes_host.rs` (the node, the writes, the clock register's 0x00051C06), `tests/sun8i_emac_host.rs` | host tests only; not run on the board |
| USB | the USB-A socket's EHCI1 and its companion OHCI1, in the one page `init` lends `usb_host` whole (100004-KRN-0302, 0303); both polled, their DMA regions uncached (100004-KRN-0304); a full- or low-speed device handed from EHCI to OHCI by the port's owner bit (100004-DRV-0067); their clocks, resets, PHY and VBUS as U-Boot leaves them | the code; `tests/usb_ohci_host.rs`; DRV's run of 2026-11-29 ([100004-DRV-0067](../../../issues/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md), [evidence.md](evidence.md)) | a wireless keyboard and mouse dongle set up on OHCI1 and claimed by `usb_hid`; with keys pressed and the mouse clicked, both interfaces' reports came in on OHCI1 and `usb_hid` took the mouse's (a `fast-test` 9ec691a06 card, 2026-11-30: not evidence for `main`); a key at the shell not shown; no high-speed device or stick tried |
| Screen | none: this board's U-Boot has no video (`CONFIG_VIDEO` off), so the loader starts without a screen | U-Boot's sources (100004-MOB-0001) | not tested |
| PMIC | the AXP313a on R_I2C (0x07081400): the system does not touch it (100004-MOB-0007) | the handoff; Linux's tree | not made |
| Calendar time | `rtc`'s Allwinner part (100004-MOB-0016) for the H616's RTC, `allwinner,sun50i-h616-rtc` at 0x07000000 (0x400, its page alone): the date as RTC_DAY_REG's count of days from 1970-01-01, as Linux's and Allwinner's drivers count it (the manual names no epoch), the time in RTC_HH_MM_SS_REG, each written once its access bit in LOSC_CTRL_REG is clear and checked as the counters read it; up to 2099-12-31, as `rtc.wit` takes. No battery on RTC-VIO: the time is lost at power-off and kept across a restart. Until it is set after its power came (a mark in GP_DATA_REG7) every reading is none, so the updater takes every release as expired rather than believe the counters' undefined power-on values. Its 32 kHz source is as U-Boot left it: neither U-Boot nor TF-A writes the RTC, and the manual's power-on source is the internal RC, which it calls not accurate; `rtc` logs LOSC_CTRL_REG at its start. **Not started yet:** `init` starts `rtc` for a PL031 only, so the boot says `rtc NOT STARTED: NO DEVICE` until `KRN` gives it this node (100004-MOB-0016, step 2, asked), or starts it with no device, when `rtc` keeps a clock in memory, lost at any restart (step 1b); and `timed` sets no clock that reads none (asked of `NET`), so after a power-on only the owner's `date set` over the link's cable could set it, once `rtc` runs. The card's `netpolicy.txt` needs `timed`'s two NTS servers and two plain ones, the plain ones for the first time after a power-on, as NTS-KE's TLS needs a time ([docs/boards/allwinner-first-boot.md](../../boards/allwinner-first-boot.md), section 10; the trade-off in [threat-model.md](threat-model.md)) | the H616 user manual (rev. 1.0, 3.13); `tests/sunxi_rtc_host.rs` against a model of its registers; U-Boot v2026.10's and Linux's trees of the board | host tests only; not started by `init`; not seen on the board |
| Entropy | no RNDR. The kernel's generator from the loader's seed (100000-KRN-0279): the seed file `MIND/RANDOM`, which `scripts/build_and_write.sh` writes on each card from Windows' generator and the loader renews before each use; `EFI_RNG_PROTOCOL` or `rng-seed` if U-Boot gives them. A card read by someone else gives them the seed. No seed: no device key, no TLS | `seed_check` in QEMU (`cortex-a72`) | not run on the board |

## The bench's components

> **A marked place, to be filled.** The maintainer (2026-11-26): «MOB будет делать работу на стенде - это не телефон, а плата разработки с добавленными компонентами». Which board the bench is built on, and each component added to it with its bus, are to be named in [issues-human, section 14](../../../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench). Each component then gets a row here, checked against the board's device tree, and stays "not tested" until a run.

| Component | Bus and address | Node in the device tree | Driver | Status |
|---|---|---|---|---|
| *to be named* | | | | |

## Conformance: what this board would change (none of it tested)

| Requirement | Status here | Why |
|---|---|---|
| MC-1.5 DMA boundary | not met, declared | The tree names an IOMMU (`allwinner,sun50i-h616-iommu` at 0x030F0000); MIND Core does not drive it, and which DMA masters it covers is not checked. `usb_host`'s EHCI and OHCI do DMA here (100004-DRV-0067), so it is in the TCB of every memory guarantee; so will the MMC and Ethernet drivers be when they use DMA. The tree names no `dma-coherent`, so DMA regions are mapped uncached (100004-KRN-0304); the OHCI's reports came in on such a mapping on a fast-test card (not evidence for `main`). U-Boot leaves its OHCI running into its own memory until `usb_host` resets it (100004-DRV-0067's progress, for KRN). |
| MC-6.4–6.9 a frozen machine | not tested | The A31's watchdog resets the board 16 s after the boot CPU's tick stops (100004-PRT-0015): read in the code, not seen here. |
| MC-9.1 the boot chain | not tested | The boot ROM, U-Boot's SPL, TF-A and U-Boot are not checked by our keys and are trusted as they are. Our loader checks the signed manifest and every image it loads, as on `virt`. |
| MC-10.5 side channels | not claimed | No PAN on the Cortex-A53: the boot line is to say `PROTECTION: PXN`. |
| MC-12.1 evidence | none | No run on this board. |

## Not yet

Everything above, run on the board: the first boot (100004-MOB-0003), Effector over UART0 (100004-MOB-0004), the MMC controller (100004-MOB-0005), the AXP313a (100004-MOB-0007), the suites in 2 GiB (100004-MOB-0008). The steps of the first boot: [docs/boards/allwinner-first-boot.md](../../boards/allwinner-first-boot.md).
