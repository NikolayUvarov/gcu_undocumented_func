# Orange Pi Zero Plus 2 (H5): what runs under MIND Core, and how to work with it

**Status:** MIND Core boots, updates itself through Effector and runs its Wi-Fi, screen, sound and IR receiver on this board (2026-12-17). This page gathers what MOB learned on it from 2026-11-29 to 2026-12-29 ([100004-MOB-0082](../../issues-done/100004-MOB-0082-the-boards-knowledge.done)). **Main task:** [100004](../../issues/100004-two-allwinner-boards-before-the-phone.md) · **Profile:** [aarch64-orangepi-zero-plus2](../profile/aarch64-orangepi-zero-plus2/README.md) (its guarantees and their limits) · **First boot step by step:** [allwinner-first-boot.md](allwinner-first-boot.md) · **The Zero 3:** [orangepi-zero3-h618.md](orangepi-zero3-h618.md)

**Scope (MC-12.1).** Everything here is one board, the maintainer's, with its expansion board, its card and its firmware. A run is evidence for the build it names. "main" below means a release built from a commit of `main`; a run of a branch or a `fast-test` card says so, and is not evidence for `main`. Chip-level facts (registers, values, sequences) are in [hwdocs/allwinner-h5.md](../../hwdocs/allwinner-h5.md), [hwdocs/allwinner-common-blocks.md](../../hwdocs/allwinner-common-blocks.md), [hwdocs/allwinner-de2-de33-hdmi.md](../../hwdocs/allwinner-de2-de33-hdmi.md) and [hwdocs/bcm43430-ap6212a.md](../../hwdocs/bcm43430-ap6212a.md). How the bench is worked is in [knowledge/24](../../knowledge/24-allwinner-boards-bench-methods.md).

## The board

| Item | Value | Source |
|---|---|---|
| Board | Orange Pi Zero Plus 2, silkscreen "Orange Pi2 Rev1.0", with the Orange Pi Zero expansion board on its 13-pin header | [100004-MOB-0002](../../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done) |
| SoC | Allwinner H5, 4 × Cortex-A53; TF-A prints `Detected Allwinner H5 SoC (1718)` | the console, 2026-12-13 (MOB-0002) |
| Memory | 512 MiB DDR3 at 0x40000000 | U-Boot's `bdinfo` (DRAM size 0x20000000) |
| Firmware on the card | U-Boot 2026.10 (built Oct 05 2026) with TF-A BL31 v2.15.0, at 8 KiB of the card. The current pin in `scripts/boards.toml` enables TWI0 and differs from the installed tree | the banners, 2026-12-13 |
| Card | 32 GB SDHC, MID 0x28, OEM "BE", 62 535 680 sectors; last written 2026-12-02 from `fast-test` 7a0af44dc with `--keep-settings` | MOB-0002; [100004-LNK-0057](../../issues/100004-LNK-0057-a-boards-card-keeps-its-agent.md) |
| Console | UART0 on the 3-pin header, an FTDI FT232R set to 3.3 V, on LEG9's COM16, 115200 8N1 | MOB-0002, [100004-MOB-0004](../../issues/100004-MOB-0004-effector-to-the-boards-over-their-uart.md) |
| Network | Wi-Fi only (the AP6212A), joined to the maintainer's access point on channel 8 | [100004-MOB-0022](../../issues/100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md) |
| Effector agent | `mind_c6011736a9a6e7b3`, host name `mind-orangepi-zero-plus2`, activated 2026-12-03; kept across the 2026-12-02 card write | LNK-0057; the profile's evidence, 2026-12-13 |
| Mode on the card | maintenance and link console, remote update, the test keys (any release the server sends is accepted) | the boot lines of 2026-12-02 ([knowledge/24](../../knowledge/24-allwinner-boards-bench-methods.md)) |
| Screen | a Lenovo P24h-10 over HDMI, run by U-Boot at 2560x1440 | [100004-MOB-0018](../../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done) |

**The reference run** is release **202612130843**, exact `main` **7ffb81e37**, 2026-12-13: slot B confirmed 40 s after ready; `check` 35 passed, 0 failed, 6 skipped ([profile evidence, 2026-12-13](../profile/aarch64-orangepi-zero-plus2/evidence.md)). Rows below that say "main, 2026-12-13" mean this run.

## Devices, and what MIND Core does with them

| Device | Hardware | MIND Core on `main` | Best evidence | Left (owner) |
|---|---|---|---|---|
| Boot, CPUs, timer | TF-A hands over at EL2; GIC-400; 24 MHz generic counter, PPI 27, no counter erratum | the kernel drops to EL1 ([100004-PRT-0014](../../issues/100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md)); four CPUs by PSCI | main, 2026-12-13: `ENTERED AT EL2`, `INIT STARTED`, 4 of 4 online, `PROTECTION: PXN`, no RNDR | — |
| Console | UART0, DesignWare 16550 at 0x01C28000 | the kernel's byte channel; `link` on it | every run since 2026-11-29 | — |
| Memory | 512 MiB | U-Boot's boot-services memory joins the frame pool ([100004-KRN-0301](../../issues/100004-KRN-0301-boot-services-memory-joins-the-frame-pool.md)) | main, 2026-12-13: a 406 MiB pool, 295 MiB free with 41 tasks; 100 424 KiB taken from boot-services memory | KRN-0301's 113 MiB not reached with a monitor: U-Boot's frame buffer splits that range (hwdocs/allwinner-h5.md) |
| microSD | SMHC0 | `sunxi_mmc`, FIFO by the CPU, polled; read-write with `mmc-write` | main, 2026-12-13: the boot volume, `log:boot0110.log` and the store; `CORRUPT=0 DAMAGED=0`; about 10 MB/s on the store's mount read | IDMAC, interrupts ([100004-MOB-0005](../../issues/100004-MOB-0005-the-allwinner-mmc-controller.md)) |
| eMMC | 8 GB on SMHC2, 8 lines | **refused on `main`** (its controller is left alone) | branch `claude/MOB-h5-bench-1213` 5d56be108, release 202612130947: identified (`8WPD3R`, MID 0x15, 7456 MiB, eMMC 5.0) and read only; it holds the vendor's Allwinner layout | init's instance ([100004-KRN-0379](../../issues/100004-KRN-0379-the-h5s-emmc-in-init-read-only.md), landing returned 2026-12-16); a write test (MOB-0005) |
| Wi-Fi | AP6212A: BCM43430A1 on SMHC1's SDIO; WL_REG_ON on PA9, set by the card's U-Boot | `bcm_fmac` (FullMAC, polled) serving `wlanfm.wit` 1.0 to `wlan`; WPA2-PSK by the firmware's supplicant with the station's PMK; mmc1 at 12.5 MHz after `init` sets its clock ([100004-KRN-0310](../../issues-done/100004-KRN-0310-init-sets-the-h5s-mmc1-module-clock.done)) | main, 2026-12-13: joined on the first try, DHCP, ping to the gateway 19 of 20; three 38.7 MB releases in about 4 min each, 0 frames dropped; `timed` set by 4 servers | weak-link and long-load stability, the frame ring (MOB-0022); the ring draft c76bde026 is not in `main` |
| Bluetooth | the AP6212A's BT part on UART1 (0x01C28400) | UART1 as a second console channel is in `main` ([100004-KRN-0378](../../issues/100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md)); no Bluetooth service on it | nothing run on the board | BT_REG_ON pin unknown; the patch file not fetched; `bt_hci` over H4 on branch `claude/100004-BLT-0016-h4-uart` |
| Screen | DE2 mixer 0, TCON TV, DW-HDMI with Allwinner's H3 PHY | U-Boot's 2560x1440 scan-out (240 MHz pixel clock) taken as the loader's GOP; the frame buffer mapped non-cacheable ([100004-KRN-0313](../../issues/100004-KRN-0313-a-framebuffer-mapped-non-cacheable-on-aarch64.md)); `sunxi_display` phase 1 checks the scan-out and does not flip | 2026-11-30, `fast-test` card 4bf0644cf: the picture sharp. The flip loop ran on releases 202612071704 and 202612130947 (branches): 3371 flips a minute, 0 missed | the flip loop (409e9307a) not in `main`; the maintainer still saw tearing when moving windows on 202612071704 ([100004-DRV-0125](../../issues/100004-DRV-0125-a-tear-free-screen-on-the-h5.md)); no reaction to an HDMI unplug |
| Sound | the codec (`allwinner,sun8i-h3-codec`) on the expansion board's line-out and MIC1 | `audio_gw`'s back end, 48 kHz stereo S16, two DMA channels, polled ([100004-DRV-0123](../../issues/100004-DRV-0123-the-h5s-audio-codec.md)) | release 202612080506 (codex branch 3d5312f92, its audio code the same as `main`'s): tones heard; a 5 s microphone capture replayed intelligibly. main, 2026-12-13: `READY`, nobody listening | left and right came out swapped through speakers not checked; `beep`'s gaps fixed in [100004-APP-0165](../../issues/100004-APP-0165-beep-plays-its-notes-as-one-stream.md) but not heard again on the board |
| IR receiver | the expansion board's receiver on R_CIR, pin PL11 | `sunxi_ir`: NEC, RC-5, RC-6 from the polled FIFO ([100004-DRV-0124](../../issues/100004-DRV-0124-the-h5s-ir-receiver.md)) | release 202612071704 (branch): fourteen NECX codes, address 0x00EF, from an LED-strip remote. main, 2026-12-13: `RECEIVING`, 8 MHz | a key reaching a program through `data/input/ir.conf`; the volume keys (54f690f8d, not in `main`) |
| USB, micro-USB | HCI0 (EHCI 0x01C1A000 and its OHCI), also the board's power input; MUSB in peripheral mode | `usb_host` on EHCI 0 and its OHCI | main, 2026-12-13: driven, port empty | MUSB, OTG ([100004-MOB-0038](../../issues/100004-MOB-0038-the-h5s-micro-usb-otg.md)) |
| USB, expansion board | two USB-A sockets on HCI2 and HCI3 | both enabled in the card's tree ([100004-MOB-0019](../../issues/100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md)); `init` lends three EHCIs ([100004-KRN-0314](../../issues/100004-KRN-0314-init-keeps-four-sunxi-ehci-nodes.md)) | main, 2026-12-13: U-Boot names all four controllers; `usb_host` EHCI 0, 1, 2 with their OHCIs, ports empty. A Logitech receiver ran on OHCI 1 only on codex branch 3d5312f92 (2026-12-08) | 2026-12-29, branch `77b510159`: hub with touchscreen on HCI2 and modem on HCI3 simultaneously. Direct touchscreen input on OHCI 1 after hub removal, also present at boot 118. Physical socket orientation not recorded |
| Calendar time | the RTC with a 32 768 Hz crystal; no battery | `rtc` selects the crystal ([100004-MOB-0021](../../issues-done/100004-MOB-0021-the-boards-rtc-keeps-time.done)); `timed` sets a clock that reads none | main, 2026-12-13: `FROM THE 32768 HZ CRYSTAL, AS AN EARLIER START SELECTED IT`; the time kept across the restart; `timed` set it, 4 of 4 servers, 1 by NTS. On 2026-12-03 `timed`'s corrections drifted about 15 ppm | the paired board record of [100004-MOB-0016](../../issues/100004-MOB-0016-the-boards-clock-so-their-updates-apply.md) |
| Watchdog, reboot | the A31's watchdog at 0x01C20CA0 | armed by the kernel at 16 s, fed by the tick; armed at 0.5 s before PSCI `SYSTEM_RESET` ([100004-PRT-0015](../../issues-done/100004-PRT-0015-the-allwinner-socs-watchdog.done), [PRT-0020](../../issues-done/100004-PRT-0020-the-watchdog-backs-a-reboot.done)) | main + `watchdog-test`, 2026-12-13: the board restarted 16.0 s after every CPU stopped, then fell back to its confirmed slot; a reboot reached the SPL 0.56 s after `REBOOT VIA PSCI` | a board stopped in U-Boot needs a power cut |
| LEDs | green power on PL10, red status on PA17 | U-Boot lights both; the kernel flips PA17 every second with its tick ([100004-PRT-0019](../../issues-done/100004-PRT-0019-the-status-led-blinks-with-the-tick.done)) | the maintainer saw it blink, 2026-11-29 (`fast-test` cards) | the LED seen still when the kernel stops |
| Device key, entropy | no RNDR | the loader's seed file `MIND/RANDOM`; the device key kept on the card, not sealed (no TPM) | 2026-12-03 (branch): `NO TPM: THE DEVICE KEY IS KEPT ON DISK, NOT SEALED` | — |
| I2C | TWI0 on header pins 3 and 5, disabled in the tree | `sunxi_i2c` has the H5's profile ([100004-KRN-0366](../../issues/100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)); the firmware that enables `i2c0` (`f7111a26…`) is pinned but not on the card | boot 117 refused the disabled node. [Boot 118 with TWI0 enabled in RAM](../../hwdocs/gy-521.md#one-boot-with-an-empty-header) scanned the empty bus at 100 kHz | sensor and permanent firmware ([100004-MOB-0006](../../issues/100004-MOB-0006-i2c-and-the-h5s-sensors.md)) |
| SPI1, thermal sensor | SPI1 disabled, shares pins with UART3; THS at 0x01C25000 | none | nothing run | [100004-MOB-0035](../../issues/100004-MOB-0035-spi-on-the-boards-and-the-zero-3s-nor-read-only.md); the THS binding ([100004-KRN-0371](../../issues/100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md)) |

## What was measured on it

On `main` 7ffb81e37, 2026-12-13 (`kbench --quick` and `bench --quick` on the console, [100004-MOB-0008](../../issues/100004-MOB-0008-memory-and-ipc-on-the-boards.md); the bench's archive `logs-2026-12-13/h5/`, not committed):

| Measurement | Median |
|---|---|
| a call and its reply | 39.7 µs (fastest 24.0 µs) |
| the same with a lent page | 95.2 µs |
| a program started | 56.0 ms |
| 1 MiB taken, touched, freed | 4.55 ms |
| sleep 1 ms / 10 ms | 1.03 ms / 10.0 ms |
| SHA-256 of 4 MiB | 17.9 ms (223 MiB/s) |

- **Late wake-ups:** about 500 of 78 000 timed waits a minute came more than 2 ms late, the worst 38–39 ms, most of them queued behind another task; before [100004-KRN-0328](../../issues-done/100004-KRN-0328-a-deadline-sooner-than-the-aarch64-tick.done) it was 6060 of 18 903.
- **Wi-Fi transfers:** 1 MiB in 7.368 s (2026-12-08, release 202612080419, a branch), about 160 KB/s over 38.7 MB on `main` (2026-12-13); the fastest, 173 KiB/s for 2 MiB, used the frame ring that is not in `main` ([hwdocs/bcm43430-ap6212a.md](../../hwdocs/bcm43430-ap6212a.md)).

## How to work with it

- **Console and cable.** COM16 on LEG9, one process at a time (`mindlink.exe --baud 115200 COM16 …`). `hello`, `log`, `put`, `get`, `run`, `replace`, `reboot` work; `log from=0` reads about 55 KB in 7 s.
- **Releases** go through the Effector server to `mind_c6011736a9a6e7b3` as `update_agent` operations; the board confirms a trial once the server accepts its heartbeat (34 to 135 s after ready, depending on the link). **A release for this board must keep the Wi-Fi path** (`bcm_fmac`, `wlan`, the grants): without it the board has no network, the trial is refused after 600 s and the board falls back.
- **The Wi-Fi firmware** is proprietary and never on a card or in a release: it was put once over the cable into `data/firmware/brcm/` and survives slot updates.
- **The network** is remembered in `keystore`; the board joins it at every start. How it was joined without any session reading the passphrase: [knowledge/24](../../knowledge/24-allwinner-boards-bench-methods.md).
- **Logs** come through Effector (`collect_logs`, `ring` or the whole `boot` log) or over the cable.
- **The maintainer's hands** are needed for a card write, a power cut, a USB device in a socket, judging the screen, listening, and the IR remote.

## Not working or not done yet

- The flip loop and tear-free screen (DRV-0125); landing 409e9307a and the sleeping poll f4eb2ac8e.
- A controlled left/right check of the sound, and a listening run after APP-0165 (DRV-0123).
- IR keys mapped and delivered; the volume keys (DRV-0124).
- The eMMC in `init` (KRN-0379); any eMMC write (MOB-0005).
- Direct OHCI input with both expansion sockets populated on `main` (MOB-0019); the micro-USB as OTG or gadget (MOB-0038).
- Bluetooth; I2C on the header (needs an enabled TWI0 node); SPI1; the thermal sensor.
- Wi-Fi on a weak link and under long load; the frame ring (MOB-0022). A cold power-on start of the current Wi-Fi driver is not recorded.
- Remote power for the bench ([100004-MOB-0009](../../issues/100004-MOB-0009-the-benchs-power-switched-by-agents.md)): a board stopped in U-Boot or on a bad card needs the maintainer.

## Records this page supersedes (2026-12-17)

These older statements on `main` are contradicted by the dated runs above and were left as they are, as they belong to versioned or other records; this page has the later evidence:
- The profile's rows "Memory", "Interrupts", "Timer", "CPUs" ("host test of the tree only"), "Status LED" ("not seen on the board").
- [100004-MOB-0005](../../issues/100004-MOB-0005-the-allwinner-mmc-controller.md): "not tested: the H5 at all".

## Expansion hub and touchscreen, 2026-12-29

Bench release 202612130947, branch `5d56be108bc1`, slot B, boot 116.
The serial capture through 343 s has SHA-256
`0bd8a06032ca5cf2bca5d9787bf6d0b83be13e0e70643cf0981787201ea2e4aa`.
Controller indices are the order in this device tree (HCI0, HCI2, HCI3).

- EHCI 2 saw high-speed `2c7c:0125` at 1.033 s. The owner identified the
  device as an EC25 in a USB enclosure. Enumeration alone says nothing
  about AT, SIM, registration or data service.
- At 233.499 s EHCI 1 saw high-speed `05e3:0608`. At 233.975 s it saw
  full-speed `222a:0001` through that hub's translator on port 4. Interface 0
  exposes a 749-byte report descriptor, endpoint 81. Interface 1 advertises
  a boot keyboard, endpoint 82. The glass is sold as GT911. The host sees
  the USB adapter and cannot confirm the underlying I2C chip from that ID.
- The first interrupt packet after the owner's touches was 52 bytes at
  343.211 s. The digitizer report ID is 0x15. Its first contact had the tip
  set, X=0, Y=69. The old tablet parser used bits 368 and 384 (tenth slot).
  The [primary contact driver](../../issues/100004-DRV-0160-h5-usb-touch.md)
  uses the logical maxima 800 and 480 to scale to the screen. These are
  coordinates in the report. They do not identify a panel resolution.
  HID field meanings follow the [USB-IF Usage Tables](https://usb.org/sites/default/files/hut1_2.pdf)
  (Digitizers) and [parallel reports](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/touchscreen-packet-reporting-modes).

For the physical test we replaced only `usb_hid` in boot 116 via the serial
link at 788.598 s. Source `77b510159` was built against the running ABI 46
using the release's libraries (ELF SHA-256
`a81e28992f48202e9b002a3f5ab3029eb1320e377c6216275024b361f7944c76`).
A tap, diagonal stroke and two fingers with the first lifted before the
second each yielded one successful DOWN/UP pair at 860.588/860.699,
862.290/863.425 and 864.666/865.987 s. The serial log SHA-256 is
`34efb918bf3250e6cb4b8a6a24911930ea837ea277ef53dae1d473683fb30abc`.
This records press and release only. It does not measure cursor motion,
calibration, gestures or removal of the hub while pressed.

Boot 117 ran the complete `77b510159` release 202612291559 in slot A.
U-Boot saw three devices including the root on usb@1c1c000, two on
usb@1c1d000. The kernel halted both EHCIs and reset their companions.
MIND saw the same hub and digitizer on EHCI 1 and the modem on EHCI 2.
A temporary USB driver then [reported five modem interfaces](../../hwdocs/quectel-ec25.md#expansion-hci3-2026-12-29)
before returning to the release driver. The boot log records no graphics output.
At 3.386 s the driver selected report 21 with 800×480 logical range.
TWI0 was disabled in the installed tree. Changing an OS slot does not
replace U-Boot. See the [boot record](../profile/aarch64-orangepi-zero-plus2/evidence.md#boot-117-on-2026-12-29).

[Direct USB test](../profile/aarch64-orangepi-zero-plus2/evidence.md#direct-input-and-a-one-boot-twi0-on-2026-12-29).
Plugging the same adapter straight into the expansion socket after
removing the hub switched it to OHCI 1 without a restart. Press and
release reached the kernel on boot 117. In the
[boot 118 disconnect test](../profile/aarch64-orangepi-zero-plus2/evidence.md#direct-glass-disconnect-during-boot-118)
both interfaces came back but the host logged no incoming touch report.
Keep direct input under investigation.

For an HDMI panel on this H5, power the panel before boot and verify its
preferred detailed timing. U-Boot v2026.10 (GPL-2.0+, `drivers/video/sunxi/sunxi_de2.c`,
`drivers/video/display-uclass.c`) reads the display timing and supplies the
framebuffer. An actual 1024×600 mode and the mapping at all four corners
remain to be checked on the proposed panel.
