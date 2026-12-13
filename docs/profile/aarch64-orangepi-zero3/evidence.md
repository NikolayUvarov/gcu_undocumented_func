# Evidence — `aarch64/OrangePi-Zero3-0` (a skeleton: no run on the board yet)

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
