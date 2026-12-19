# Evidence — `aarch64/OrangePi-Zero3-0`

A statement of this profile becomes tested only by a run on this board, recorded here with its configuration: the board's revision, the card's SHA-256, U-Boot's and TF-A's versions from the banner, the adapter's chip, the host and its port (MC-12.1). Tests are not proofs (MC-12.2).

## Historical stage-1 checklist (100004-MOB-0003)

Checked from the console by `scripts/board_stage1.py` ([docs/boards/allwinner-first-boot.md](../../boards/allwinner-first-boot.md)).

| Statement | Run | Status |
|---|---|---|
| U-Boot's banner, then our loader's lines | — | not tested |
| The kernel's board line from U-Boot's tree, then `INIT STARTED` | — | not tested |
| Four CPUs online, each ticking | — | not tested |
| The kernel's clock against the host's | — | not tested |
| The memory map, 2 GiB less the firmware's | — | not tested |
| The shell's prompt on UART0 | — | not tested |
| A reboot through PSCI | — | not tested |
| The RTC: no time after a power-on, then set and read, kept across a restart (100004-MOB-0016) | — | complete sequence not recorded in this checklist; RTC integration and later observations are described in the current profile |
| The bench's components | — | to be named |

## USB on the board (100004-DRV-0067)

| Statement | Run | Status |
|---|---|---|
| OHCI1 answers at 0x400 of EHCI1's page (revision 0x10), its clocks and reset as U-Boot left them; EHCI hands a full-speed device's port to it, and `usb_host` sets the device up there: a Logitech receiver 046D:C534, its keyboard and mouse interfaces claimed by `usb_hid`, their interrupt endpoints polled, control transfers in and out (the keyboard's lights) | DRV, 2026-11-29: the card of `fast-test` d764b730f, `usb_host` of `claude/100004-DRV-0067-ohci` replaced over the link (`mindlink replace`, until the next boot), COM3 on LEG9 through the board's FTDI adapter; the log in the issue | seen |
| A key typed on that keyboard reaches the shell; the mouse moves a pointer | — | not tested (needs the maintainer's hands) |
| A stick, or any high-speed device, on EHCI1 | — | not tested |

## What exists before the board, and what it is evidence of

| Statement | Evidence | Of what only |
|---|---|---|
| The kernel's reader takes the GIC, the timer, PSCI, four CPUs and the 16550 console from Linux v6.12's tree of this board | `tests/fdt_host.rs` (`the_orange_pi_zero3s_tree`), `tests/nodes_host.rs` | Linux's tree, not U-Boot's copy, on the host |
| The card's layout: U-Boot at 8 KiB, the partitions from 4 MiB, the volumes read whole | `tests/board_image_test.py` | the card's bytes, made on the host |
| MIND Core boots to the shell under U-Boot's UEFI at EL2 on four Cortex-A53 | the CI group `aarch64: the board from a device tree, under U-Boot` | QEMU `virt` only (MC-12.1) |


## 2026-12-07: the first screen from main

**Configuration:** the maintainer's Orange Pi Zero 3 (H616/H618 family), the existing SD card and firmware, Lenovo P24h-10 over HDMI, FTDI UART on LEG9's COM3 at 115200. The PCB revision, card image hash, and firmware banners were not recaptured; no whole-card or firmware identity is claimed. Release **202612071701**, exact `main` **1ce4c4de371dd6d913c45f358f4cb0fae4f0310b**, built for aarch64 on LEG9. The release bundle's SHA-256 is `435eeab087bfba7419c926402c698b5236db7f189843208bb46a69594715e52b`.

Effector update operation `20261207170325.122827049_005813` completed with slot A confirmed and B as fallback. Boot log `log:/boot0007.log`, collected by operation `20261207171220.043599307_005816` (35167 bytes, SHA-256 `94197bd590f82ffb22f993fec1188ceaff67bc13483ee6e694926c8bb6edd44f`):

```text
[3.396] sunxi_display: REGION 8100 KIB AT 0x40050000, THE FIRST SCREEN
[3.608] sunxi_display: MONITOR: LEN 61AE "P24h-10" (2017), EDID 1.3, HDMI
[3.611] sunxi_display: LIT: 1920X1080 AT 60.000 HZ, 148.500 MHZ (CTA-861 1080P60, LISTED), DVI, FROM 0x40050000 PITCH 7680; THE PHY LOCKED IN 203 US
[3.611] sunxi_display: THE REGION IS THE FIRST SCREEN: THE COMPOSITOR DRAWS INTO IT
[20.956] init: TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT 16 S AFTER READY
[21.151] updater: RECORD MIND/BOOT1 SEQUENCE 20: SLOT A, FALLBACK B, 0 TRIES, CONFIRMED, FLOOR 1, KEY FILE 1
```

The excerpt omits log prefixes but retains the values. The captured screenshot (Effector operation `20261207171124.319358582_005815`, 85701 bytes, SHA-256 `19eede882846970cdb75c8cf59e9f10dd457edc48ccf9756d614cd2a1c476f40`) shows the shell console. It establishes that the compositor draws the screen; it does not establish that the HDMI cable and monitor show it. The maintainer subsequently confirmed that the console is visible and sharp on the physical HDMI monitor. Unplug/replug remains pending. These observations are for this board and release only, not QEMU or other monitors (MC-12.1).


## 2026-12-08: confirmed agent update and display retained

Same bench board, card, firmware and monitor as the named December 7 run; their complete identities were not recaptured. Shared aarch64 release **202612080506**, combined own-branch source **3d5312f924737321a269ccf46cff2812425babb5**, built on its own branch and published in raw fast-test 313f04b74 before hardware checks. Bundle 33,035,568 bytes, SHA-256 `f810aa38d1eb346fbe536d5663741734876b7a7e929dc0001d6dd09eaf354c0d`.

Effector operation `20261208052518.945396530_005878` ran from 05:25:26.656 to 05:29:39.760 UTC and completed with **slot B confirmed**; slot A keeps 202612071701. The new EFF-0038 agent read 19 saved results with its trial journal held read-only, connected using the existing explicit `token none`, then compacted only after init confirmation and returned the kept update result. Init accepted the heartbeat 16 s after READY. Native x86/aarch64 update/rollback evidence is separate in [the EFF validation](../../validation/2026-12-08-effector-trial-journal.md); no physical forced fallback was performed here.

`sunxi_display` again reads the P24h-10 EDID and reports 1920x1080 at 60 Hz, pixel clock 148.5 MHz, pitch 7680; the PHY locks in 204 us and the compositor draws the first screen. Screenshot operation `20261208053049.670417078_005880` returns a readable console, including trial confirmation and the final ACK. The gateway's PNG is scaled to 1280x720; this does not change the logged hardware mode. The maintainer's physical clarity confirmation remains the December 7 observation, not a new visual assertion. HDMI reconnect is still pending.
This dated record was restored from `69483fad8` during the 2026-12-11 status audit; the source branch itself is not claimed landed.

## 2026-12-13: Ethernet ping, USB, hot-plug and the watchdog

**Configuration:** the maintainer's Orange Pi Zero 3, its card (SDHC "EB1QT", MID 0x1b), U-Boot SPL and U-Boot 2026.10, TF-A BL31 v2.15.0 (the console's banners), the Lenovo P24h-10 on HDMI, a MikroTik switch in switch mode, FTDI UART on LEG9's COM3 at 115200. The card's whole image hash and the PCB revision were not taken.

| Statement | Run | Status |
|---|---|---|
| `sun8i_emac` links at 1000 Mbit/s full duplex, `netstack` takes a DHCP lease, and a host on the LAN pings the board (LEG9, 20 of 20, 1–14 ms; LEG9's ARP has the driver's MAC) | release 202612130657, exact `main` 7ffb81e37 (100004-DRV-0120) | seen |
| Four CPUs online (`cpus`), 1956 MiB in the frame pool (`free`), a reboot on command through PSCI | the same release (100004-MOB-0003) | seen |
| A USB stick (8564:1000) on the USB-A socket's EHCI1 at high speed: its capacity and MBR read by `usb_storage` | the same release (100004-DRV-0067) | seen |
| A low-speed USB keyboard (17EF:60A1) handed to OHCI1, claimed by `usb_hid`, `hello` typed at the shell | release 202612080506, `codex/100004-DRV-0125-h5-tearing` 3d5312f92, **not in main** (100004-DRV-0067) | seen on that build only |
| HDMI unplugged and replugged twice: the hot-plug line followed, the EDID read again, 1920x1080 lit again | the same branch build (100004-DRV-0122) | seen in the log on that build only; the monitor's picture after it not reported |
| A trial whose CPUs all stop is reset by the A31 watchdog 16 s later, and the board falls back to its previous slot | release 202612130651: `main` 7ffb81e37 with `watchdog-test` (100004-PRT-0015) | seen |
| The status LED stays still while the CPUs are stopped | the same test (100004-PRT-0019) | the maintainer watched; his report pending |

These hold for this board and these builds only (MC-12.1).

## 2026-12-13: the I2C bus and the AXP313A, read through MIND

**Configuration:**
- the maintainer's Orange Pi Zero 3 on its existing card and firmware; the card's and the firmware's identity were not recaptured;
- release `202612130721` of `claude/100004-MOB-0006-sunxi-i2c` at `72f0b75d44a7` (init's line `BUILD: … COMMIT 72f0b75d44a7`), built on LEG9 and signed with the test key;
- installed by Effector's `update_agent` (operation `20261213072146.657965436_001127`): slot B confirmed.

**The first boot.** Its log, collected by operation `20261213072607.969117720_001130` (35718 bytes, SHA-256 `e929e1a7812189c780cf9f505b285a43c1df9dc89ae995643335cae433d38c11`):

```text
[3.573] sunxi_i2c: allwinner,sun50i-h616-i2c AT 0x7081400: FOUND STATUS 0xf8 CCR 0x58 LCR 0x3a; RESET TO 100000 HZ OF A 24000000 HZ INPUT: STATUS 0xf8, SDA HIGH, SCL HIGH; POLLED; SERVING i2c.wit 1.0 BY BADGE
[3.584] axp_pmic: ON THE I2C BUS AT 0x7081400, 100000 HZ: ADDRESSES 0x36-0x36, READ ONLY
[3.592] axp_pmic: VERSION 0x4b (AXP313A); OUTPUTS 0x1f; READ IN 3468 US
[3.602] axp_pmic: RAILS: DCDC1 0.900 V ON; DCDC2 1.000 V ON; DCDC3 1.100 V ON; ALDO1 1.800 V ON; DLDO1 3.300 V ON;
[5.001] kernel: PLATFORM NODE 22 (allwinner,sun50i-h616-r-ccu) REGISTER +0x19C: 0x00010001 -> 0x00010001
[5.001] kernel: PLATFORM NODE 25 (allwinner,sun50i-h616-r-pinctrl) REGISTER +0x0: 0x00000033 -> 0x00000033
```

**A restart with `axp_pmic` running.** An Effector `reboot` was made at 07:26 UTC. The next boot's log (33458 bytes, SHA-256 `8f25da94fab70a4dc9aa86e00664ca6db960d5e35226f238235655d07ceba2e7`) shows the same lines: the controller idle (`STATUS 0xf8`) and the same version and rails.

**What this establishes, on this board and this build:**
- init bound R_I2C on the tree's exact tuple;
- U-Boot had left R_TWI_BGR's gate and reset and PL0/PL1's `s_i2c` set, so init read them and wrote nothing;
- the controller works polled;
- the AXP313A answers at 0x36 with version 0x4B;
- its five outputs are on at values within the tree's limits: DCDC1 0.81–0.99 V, DCDC2 0.81–1.1 V, DCDC3 1.1 V, ALDO1 1.8 V, DLDO1 3.3 V;
- after the firmware's reset path the controller is found idle again.

**What it does not establish:**
- **The voltages** are the PMIC's registers as decoded by Linux's ranges, not a voltmeter's reading.
- **The bus rate.** U-Boot left CCR 0x58 (M 11, N 0). MIND sets M 11, N 1: 100 kHz by the H6 manual's formula, 50 kHz by Linux's sun6i formula. Nothing measured it on the wire.
- **The badge refusals** (100004-KRN-0366, condition 2) are shown on the host, not here: no client on the board asks a foreign address.
- **A power-off from the shell with `axp_pmic` running** (condition 3) is not made: the board would stay off until a person powers it on.

## 2026-12-13: the SPI NOR read through MIND, read only

**Configuration:** the same board and card. Release `202612131158` of `claude/100004-MOB-0035-sunxi-spi` at `4297b6f635fd`: `main` bf012e38c, with 100004-KRN-0367, plus the I2C and SPI branches. Test key; Effector operation `20261213115930.619492243_001367`, slot B confirmed. Boot log 34898 bytes, SHA-256 `17bb66d7269523c769c8afc2c33d4681e0dffcb6a033d0a3227290eef47d6688`:

```text
[3.593] sunxi_spi: allwinner,sun50i-h616-spi AT 0x5010000: FOUND GCR 0x00000080 TCR 0x00000087 CCR 0x0002; RESET TO 1000000 HZ OF A 24000000 HZ MODULE CLOCK, MODE 0, GCR 0x00000083; POLLED; SERVING spi.wit 1.0 BY BADGE
[3.613] spi_nor: ON THE SPI BUS AT 0x5010000, 1000000 HZ: CHIP SELECT 0, A FLASH'S READS ONLY
[3.632] spi_nor: JEDEC ID 5e 40 18: ZBIT, 16 MIB
[3.683] spi_nor: SFDP 1.6, 1 PARAMETER HEADERS
[3.704] spi_nor: STATUS 0x00
[3.902] spi_nor: ITS FIRST 16 KIB READ IN 279489 US (FROM THE JEDEC ID ON): SHA-256 e76e8a68bb468cfde7e8daba08229e31fbce44c3e868616f4dd7acdf40f4e223; FIRST 16 BYTES be0400ea65474f4e2e42543047d7db02
[5.005] kernel: PLATFORM NODE 4 (allwinner,sun50i-h616-ccu) REGISTER +0x96C: 0x00000000 -> 0x00010001
[5.005] kernel: PLATFORM NODE 4 (allwinner,sun50i-h616-ccu) REGISTER +0x940: 0x00000000 -> 0x80000000
[5.005] kernel: PLATFORM NODE 9 (allwinner,sun50i-h616-pinctrl) REGISTER +0x48: 0x75555777 -> 0x75544474
[20.656] init: TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT 16 S AFTER READY
```

**What this establishes, on this board and this build:**
- U-Boot had left SPI0 gated, with its module clock off and PC0–PC4 not as SPI. init opened SPI_BGR and SPI0_CLK and set PC0, PC2, PC3 and PC4 to function 4 in the status LED's bank, which 100004-KRN-0367 now allows. PC1's nibble and PC5–PC7's stayed as they were.
- The controller works polled at 1 MHz.
- The flash answers JEDEC ID 5E 40 18, ZBIT's 128 Mbit (16 MiB), with an SFDP 1.6 table.
- Its first 16 KiB were read, and their SHA-256 is recorded above. They begin with Allwinner's eGON.BT0 header, so the flash holds a boot image (whose, is not checked).
- The boot was confirmed.

**What it does not establish:**
- **That nothing was written.** The bus only lets the five read commands through; that is shown on the host. On the board it is shown only in that the chip's status stayed 0x00. A second read compared with this SHA-256 would show the contents unchanged.
- Speeds above 1 MHz.
- A second chip select.
- The H5's SPI1.

**The first SPI release, 202612130746,** failed its trial before 100004-KRN-0367: init's read in the LED's bank was refused. Since c4177cd36 such a refusal is no device, never a failed boot service.

