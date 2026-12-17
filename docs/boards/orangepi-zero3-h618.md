# Orange Pi Zero 3 (H618): what runs under MIND Core, and how to work with it

**Status:** MIND Core boots, updates itself through Effector over the board's Gigabit Ethernet and lights its HDMI output on this board (2026-12-17). This page gathers what MOB learned on it from 2026-11-29 to 2026-12-13 ([100004-MOB-0082](../../issues/100004-MOB-0082-the-boards-knowledge.md)). **Main task:** [100004](../../issues/100004-two-allwinner-boards-before-the-phone.md) · **Profile:** [aarch64-orangepi-zero3](../profile/aarch64-orangepi-zero3/README.md) (its guarantees and their limits) · **First boot step by step:** [allwinner-first-boot.md](allwinner-first-boot.md) · **The H5:** [orangepi-zero-plus2-h5.md](orangepi-zero-plus2-h5.md)

**Scope (MC-12.1).** Everything here is one board, the maintainer's 2 GB Zero 3, with its card and its firmware. A run is evidence for the build it names. "main" below means a release built from a commit of `main`. Several board records exist only on the branch `claude/100004-MOB-zero3-devices`, which has not landed (its landing was returned on 2026-12-16 with 100004-KRN-0371's); they are marked "recorded on the branch". Chip-level facts are in [hwdocs/allwinner-h616-h618.md](../../hwdocs/allwinner-h616-h618.md), [hwdocs/allwinner-common-blocks.md](../../hwdocs/allwinner-common-blocks.md), [hwdocs/allwinner-de2-de33-hdmi.md](../../hwdocs/allwinner-de2-de33-hdmi.md), [hwdocs/allwinner-sun8i-emac.md](../../hwdocs/allwinner-sun8i-emac.md) and [hwdocs/axp313a.md](../../hwdocs/axp313a.md) (these files reach `main` through the landing queue with 100004-MOB-0082). How the bench is worked is in [knowledge/24](../../knowledge/24-allwinner-boards-bench-methods.md).

## The board

| Item | Value | Source |
|---|---|---|
| Board | Orange Pi Zero 3, 2 GB | the maintainer's handoff ([100004](../../issues/100004-two-allwinner-boards-before-the-phone.md)) |
| SoC | Allwinner H618 (the H616 family), 4 × Cortex-A53; TF-A prints `Detected Allwinner H616 SoC (1823)` | the console, 2026-11-29 ([100004-MOB-0003](../../issues/100004-MOB-0003-the-first-boot-on-the-h618.md)) |
| Memory | 2 GiB LPDDR4 (`DRAM: 2048 MiB`); TF-A's BL31 keeps 0x40000000–0x4003FFFF | MOB-0003; TF-A v2.15.0's sources |
| Firmware on the card | U-Boot 2026.10 with TF-A BL31 v2.15.0 at 8 KiB of the card, no video and no network in U-Boot; pinned in `scripts/boards.toml` | MOB-0003, [100004-MOB-0001](../../issues/100004-MOB-0001-the-boards-sd-card.md) |
| Card | SDHC "EB1QT", MID 0x1b, OEM "SM", 62 521 344 sectors; last written 2026-12-02 from `fast-test` 7a0af44dc | MOB-0003, [100004-LNK-0057](../../issues/100004-LNK-0057-a-boards-card-keeps-its-agent.md) |
| Console | UART0 on the 3-pin header, an FTDI FT232R (USB 0403:6001), on LEG9's COM3, 115200 8N1 | MOB-0003 |
| Network | Gigabit Ethernet through a switch on the maintainer's LAN; DHCP | [100004-DRV-0120](../../issues/100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.md) |
| Effector agent | `mind_1e8775b267ad2e3c`, host name `mind-orangepi-zero3`, activated 2026-12-02. The card's earlier agents (`mind_b91c6071877800c1`, `mind_f808848841176c39`) were lost with the cards written over them | LNK-0057; [100004-LNK-0055](../../issues-done/100004-LNK-0055-a-boards-card-joins-effector.done) |
| Screen | the Lenovo P24h-10 over HDMI, shared with other machines | [100004-DRV-0122](../../issues/100004-DRV-0122-the-zero-3s-hdmi-display.md) |
| Without the card | the board boots from its SPI NOR flash, shows a picture, and that boot fails (the maintainer, 2026-11-29) | [100004-MOB-0014](../../issues-done/100004-MOB-0014-the-cards-u-boot-lights-the-status-led.done) |

**Reference runs:** release **202612071701**, exact `main` 1ce4c4de3, 2026-12-07 (the first screen, [profile evidence](../profile/aarch64-orangepi-zero3/evidence.md)); release **202612130657**, exact `main` 7ffb81e37, 2026-12-13 (Ethernet, USB, HDMI replug; recorded on the branch); release **202612131221**, exact `main` f401d5ecf, 2026-12-13 (six hours of `timed`).

## Devices, and what MIND Core does with them

| Device | Hardware | MIND Core on `main` | Best evidence | Left (owner) |
|---|---|---|---|---|
| Boot, CPUs, timer | TF-A hands over at EL2; GIC-400 at 0x03021000; 24 MHz counter, PPI 27 | the kernel drops to EL1 ([100004-PRT-0014](../../issues/100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md)); four CPUs by PSCI | `fast-test` 5bf3e32b1, 2026-11-29: the board line, `27 DEVICE NODES TO LEND`, `PROTECTION: PXN` | the `ENTERED AT EL2` line recorded on `main` |
| Console | UART0, DesignWare 16550 at 0x05000000 | the kernel's byte channel; `link` on it | every run since 2026-11-29 | — |
| Memory | 2 GiB | boot-services memory joins the frame pool | `fast-test` afb3a8e54: 82 032 KiB taken from it; `main` 7ffb81e37: 1956 MiB in the frame pool (recorded on the branch) | — |
| microSD | SMHC0 at 0x04020000 | `sunxi_mmc`, read-write with `mmc-write` | releases and their slot records since 2026-11-30; a 64 KiB put kept its SHA-256 across a reboot (2026-11-29, [100004-LNK-0054](../../issues-done/100004-LNK-0054-mmc-write-on-a-boards-card.done)) | IDMAC, interrupts ([100004-MOB-0005](../../issues/100004-MOB-0005-the-allwinner-mmc-controller.md)) |
| SPI NOR | ZBIT 16 MiB on SPI0 | `sunxi_spi` polled at 1 MHz; `spi_nor` may only read ([100004-MOB-0035](../../issues/100004-MOB-0035-spi-on-the-boards-and-the-zero-3s-nor-read-only.md)) | release 202612131158 (branch 4297b6f63, now in `main`): JEDEC ID 5E 40 18, SFDP 1.6, the first 16 KiB read, an `eGON.BT0` boot image | a second read to show it unchanged; speeds above 1 MHz |
| Ethernet | EMAC0 with an RGMII PHY at MDIO address 1 (ID 0x4F51E91B) | `sun8i_emac`, polled, both DMA lists; `init` opens its clocks, pins and the syscon register ([100004-KRN-0305](../../issues/100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md)) | `main` 7ffb81e37, 2026-12-13: link 1000 Mbit/s full duplex at 8.6 s, DHCP at 18.8 s; LEG9 pinged it 20 of 20, 1–14 ms (recorded on the branch). Effector over it since 2026-11-30 | throughput never measured; 10 and 100 Mbit/s; IRQ, frame ring (DRV-0120) |
| Screen | DE33, TCON TOP, TCON TV 0, DW-HDMI 2.12a with the HDMI 2.0 TX PHY; U-Boot has no video | the kernel makes a 1920x1080 first screen ([100004-KRN-0321](../../issues/100004-KRN-0321-the-zero-3s-first-screen-in-the-kernels-region.md)); `init` opens the display clocks ([100004-KRN-0320](../../issues/100004-KRN-0320-the-zero-3s-hdmi-nodes-clocks-and-grants.md)); `sunxi_display` reads EDID and lights 1080p60 DVI | `main` 1ce4c4de3, 2026-12-07: the console visible and sharp; `main` 7ffb81e37, 2026-12-13: unplugged and replugged, EDID read again and lit within 0.3 s, the picture back (recorded on the branch) | the monitor's own 2560x1440 ([100004-KRN-0373](../../issues/100004-KRN-0373-the-zero-3s-first-screen-in-the-asked-mode.md), DRV-0148 on the branch); colour order not confirmed; other monitors; page flip |
| USB-A | HCI1 (EHCI 0x05200000 and its OHCI) | `usb_host` on EHCI 1 and its OHCI; full- and low-speed devices handed to the OHCI ([100004-DRV-0067](../../issues/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md)) | `main` 7ffb81e37: a stick (8564:1000) read at high speed (recorded on the branch); a Logitech receiver's reports on OHCI 1 (`fast-test` 9ec691a06, 2026-11-30) | hubs: with `main`'s 5 ms reset recovery a hub fell to full speed; with 10 ms (bench release 202612130919, DRV-0149 on the branch) it held high speed; unplugging behind a bus-powered hub dropped the hub |
| USB-C | MUSB (OTG) in peripheral mode; the board's power input | none | — | the bench powers the board through it, so the board cannot be a host there (100004-MOB-0033, on the branch) |
| Wi-Fi, Bluetooth | UWE5622 on SMHC1, disabled in the tree | none | — | no mainline driver, proprietary firmware; reset and clock pins from vendor trees only (MOB-0034 on the branch) |
| PMIC | AXP313A on R_I2C at 0x36 | `sunxi_i2c` polled; `axp_pmic` reads the version and five rails and cannot write ([100004-MOB-0007](../../issues/100004-MOB-0007-the-axp313a-pmic.md)) | release 202612130721 (branch 72f0b75d4, now in `main`): version 0x4B, DCDC1 0.90 V, DCDC2 1.00 V, DCDC3 1.10 V, ALDO1 1.80 V, DLDO1 3.30 V, all on | setting a rail; a power-off with `axp_pmic` running |
| Calendar time | RTC with the internal RC only (no 32 kHz crystal input); no battery | `rtc` selects the RC calibrated against the 24 MHz crystal (MOB-0021); `timed` sets a clock that reads none | 2026-11-30 (`fast-test` 9eb773fff): uncalibrated 15 % slow, calibrated about 2 ppm with a constant phase of −0.5 to −0.75 s. `main` f401d5ecf, 2026-12-13: first set at 24.8 s, after six hours `NOTHING SET: THE CLOCK IS -451 MS OFF` | the paired board record of [100004-MOB-0016](../../issues/100004-MOB-0016-the-boards-clock-so-their-updates-apply.md) |
| Watchdog, reboot | the A31's watchdog at 0x030090A0 | as on the H5 | TF-A's PSCI reset worked even before the 0.5 s backstop (2026-11-29). Release 202612130651 (`main` 7ffb81e37 + `watchdog-test`): reset 16.0 s after the freeze, fell back to its slot (recorded on the branch) | — |
| LEDs | red power on PC12, green status on PC13 | U-Boot lights both; the kernel flips PC13 with its tick | 2026-11-29 (`fast-test`): blinking; release 202612130735: stood still when the CPUs froze (the maintainer: «да мигать перестал»; recorded on the branch) | — |
| Thermal sensors | four (GPU, VE, CPU, DDR) at 0x05070400 | **none on `main`** | release 202612131930 (branch 07c58293c, not landed): 43.0–44.9 °C at 4.9 s after start | landing [100004-KRN-0371](../../issues/100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md) with DRV-0147 |
| CPU clock | PLL_CPUX | **none on `main`** | release 202612131831 (branch 2388f7d51, not landed): 1008 MHz, read only | landing [100004-KRN-0372](../../issues/100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md) |
| UART5 | at 0x05001400, disabled | none | — | [100004-KRN-0370](../../issues/100004-KRN-0370-the-zero-3s-uart5-in-init.md) |

## How to work with it

- **Console and cable.** COM3 on LEG9, one process at a time (`mindlink.exe --baud 115200 COM3 …`); `log from=0` reads about 60 KB in 7.3 s. Since 2026-12-13 every session takes the board's lock file on LEG9 before a release, a reboot or a console session ([knowledge/24](../../knowledge/24-allwinner-boards-bench-methods.md)).
- **Releases** go through the Effector server to `mind_1e8775b267ad2e3c`; the board confirms a trial 16 s after ready.
- **Do not boot it with a second MIND disk in the USB-A socket** on a `main` before round 243: on 7ffb81e37 a stick with a MIND image made `init` refuse the store ("2 CANDIDATES") and run on a RAM store; 307-KRN-0377 fixed the choice.
- **The screen is shared:** the Zero 3's HDMI goes to the same Lenovo P24h-10 as other machines; "no signal" on it may be another machine's input (MOB-0018).
- **The maintainer's hands** are needed for a card write, a power cut, a USB device, judging the screen. The next card write is to keep `mind_1e8775b267ad2e3c` with `--keep-settings` (LNK-0057).

## Not working or not done yet

- Branch records to land: the Ethernet ping, the HDMI replug, the stick, the watchdog reset, the LED standing still, the thermal sensors and the CPU clock (`claude/100004-MOB-zero3-devices`, `agy/100004-KRN-0371-ths-in-init`, `agy/100004-KRN-0372-zero3-cpu-clock-line`; KRN asked for one request with 205-DRV-0153).
- The monitor's own 2560x1440 (KRN-0373, DRV-0148); its PLL setting is not checked against an H616 manual, which the repository does not hold.
- Ethernet throughput; HDMI audio and infoframes; page flip on DE33.
- USB hubs at high speed on `main` (DRV-0149); the USB-C (MOB-0033); the UWE5622 (MOB-0034); UART5 (KRN-0370); per-pin grants ([100004-KRN-0369](../../issues/100004-KRN-0369-one-pin-lent-to-a-driver.md)).
- Setting a PMIC rail; a power-off from the shell (it needs the maintainer to power the board on again).
- Remote power for the bench ([100004-MOB-0009](../../issues/100004-MOB-0009-the-benchs-power-switched-by-agents.md)).

## Records this page supersedes (2026-12-17)

These older statements on `main` are contradicted by the dated runs above and were left as they are, as they belong to versioned or other records; this page has the later evidence:
- The profile's rows "Status LED" and "No screen" ("not seen on the board"), "Interrupts", "Timer", "CPUs" ("host test of the tree only"), "Storage" ("its SPI NOR flash is not driven", against its own SPI row), "USB" ("no high-speed device or stick tried"), "Watchdog" ("a reset by the 16 s expiry not tested"), "Entropy" ("not run on the board": `RANDOM: SEEDED FROM THE SEED FILE` was seen on `fast-test` afb3a8e54), "MC-12.1 evidence: none", the "Not yet" section, and the screen's "unplug/replug remains pending".
- The profile's Console row and MOB-0003 say UART1 to UART5 share UART0's page; in the board's tree UART4 and UART5 are in the next page, 0x05001000 (KRN-0370 has it right).
- DRV-0120 and KRN-0305 say a U-Boot without network adds no `local-mac-address`; it does, derived from the SID ([hwdocs/allwinner-sun8i-emac.md](../../hwdocs/allwinner-sun8i-emac.md)).
- The profile's evidence calls the I2C rate "50 kHz by Linux's sun6i formula"; Linux 6.6's driver uses the same 2^N formula as MIND (100 kHz); 50 kHz is TF-A's formula ([hwdocs/allwinner-common-blocks.md](../../hwdocs/allwinner-common-blocks.md)).
