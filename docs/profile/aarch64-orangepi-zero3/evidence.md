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
