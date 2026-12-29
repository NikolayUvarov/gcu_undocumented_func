# Evidence — `aarch64/OrangePi-ZeroPlus2-0`

A statement of this profile becomes tested only by a run on this board, recorded here with its configuration: the board's revision, the card's SHA-256, U-Boot's and TF-A's versions from the banner, the adapter's chip, the host and its port (MC-12.1). Tests are not proofs (MC-12.2).

## Historical stage-1 checklist (100004-MOB-0002)

Checked from the console by `scripts/board_stage1.py` ([docs/boards/allwinner-first-boot.md](../../boards/allwinner-first-boot.md)).

| Statement | Run | Status |
|---|---|---|
| U-Boot's banner, then our loader's lines | — | not tested |
| The kernel's board line from U-Boot's tree, then `INIT STARTED` | — | not tested |
| Four CPUs online, each ticking | — | not tested |
| The kernel's clock against the host's | — | not tested |
| The memory map, 512 MiB less the firmware's | — | not tested |
| The shell's prompt on UART0 | — | not tested |
| A reboot through PSCI | — | not tested |
| The RTC: no time after a power-on, then set and read, kept across a restart (100004-MOB-0016) | — | complete sequence not recorded in this checklist; RTC integration and later observations are described in the current profile |
| The bench's components | — | to be named |

## The Wi-Fi's phase 1 on the board (100004-MOB-0015)

The board on LEG9's COM16 (UART0, 115200, MIND Link); its card written from `fast-test` afb3a8e54dc7 (U-Boot v2026.10
with MOB's preboot, `init` with 100004-KRN-0306); the firmware files of `scripts/firmware/bcm43430.py` put over the link
into `data/firmware/brcm/`; `bcm_fmac` replaced over the link (not verified, until the next boot) by the build of
`claude/100004-MOB-0015-h5-wifi-board` 8ae96644e, SHA-256 `2a7f5c7b3330aa7993760a075d4c065323d25bf3bb03e37cce2f689e85c1b815`.
Run on 2026-11-30, twice on one boot (at 1501 s and 2165 s); the log lines are in the issue.

| Statement | Run | Status |
|---|---|---|
| mmc1's card clock undivided, as U-Boot leaves it: 200 kHz | `CARD CLOCK 199854 HZ UNDIVIDED (TIMED)` (CMD0 with and without its 80 clocks) | seen on one boot; U-Boot's cause not looked into |
| The AP6212 answers on mmc1's SDIO, so the module is powered: MANFID 0x02d0:0xa9a6, 2 functions, CCCR 0x32, 4 data lines | `SDIO CARD: …` | seen |
| The chip 43430 revision 1 (A1), 5 cores from its enumeration ROM, 524 288 bytes of RAM | `CHIP 43430 (0xa9a6) REVISION 1, …`, `CORE …`, `RAM: 524288 BYTES` | seen |
| The firmware (419 798 bytes) and the packed NVRAM (500 bytes) written with the ARM held and read back the same | `FIRMWARE: … READ BACK THE SAME`, `NVRAM: … READ BACK THE SAME` | seen; 10.7 s at 200 kHz |
| The firmware runs: HT, function 2 ready, `ver` and `cur_etheraddr` answered through BCDC | `FIRMWARE'S VERSION ("ver"): wl0: Mar 30 2021 01:12:21 version 7.45.98.118 (7d96287 CY) FWID 01-32059766`, `MAC ADDRESS ("cur_etheraddr"): b0:f1:ec:60:6e:a0` | seen; the frames then polled for two minutes without a failure |
| The first start after power-on with this driver | — | not tested: each run came after earlier ones on the same boot |
| mmc0's writes with `host.rs`'s first word before the command | — | not tested on the board (`tests/sunxi_mmc_host.rs` only) |

## The Wi-Fi's phase 2a on the board (100004-MOB-0015)

The same board and card; the CLM blob of `scripts/firmware/bcm43430.py` (4733 bytes) put with the other files into
`data/firmware/brcm/`; `bcm_fmac` replaced over the link by builds of `claude/100004-MOB-0015-h5-wifi-scan`, the last
928310ca0, SHA-256 `0c966a2604bbff63c0d64a5ab42042a642e8732cd2f159226138c6a25be849b9`. Run on 2026-11-30, four builds
on two boots, each after the card's own phase-1 driver or another build on the same boot; the log lines are in the
issue.

| Statement | Run | Status |
|---|---|---|
| The firmware takes the CLM blob in four chunks by `clmload` | `CLM: 4733 BYTES IN 4 CHUNKS ("clmload"), STATUS ("clmload_status") 0: TAKEN`; `clmver` `API: 12.2; Data: Cypress.CYW4343W; …` | seen in every run |
| The firmware's country, never set by the driver: `#n` before the CLM, `US` revision 0 after; 11 channels allowed | `COUNTRY ("country") …`, `CHANNELS ALLOWED NOW (WLC_GET_VALID_CHANNELS): 11 OF THEM: 1 … 11` | seen; a network on channel 12 or 13 would not be seen |
| `event_msgs` set to the events a scan and a join need, read back the same; the chanspecs D11AC | `EVENTS ("event_msgs"): …, READ BACK THE SAME`, `CHANSPECS (WLC_GET_VERSION): D11AC (2)` | seen |
| An active scan of the allowed channels ends by the firmware's SUCCESS, its networks with channel, width, RSSI and security | `SCAN: 7 NETWORKS IN 484 MS; 20 RESULTS, 13 REPEATS, …; ENDED: SUCCESS` and a `NETWORK …` line each | seen: 6 to 8 networks in 484 to 502 ms, 20 and 40 MHz, OPEN to WPA2/WPA3, one hidden; whether each is what is on the air not checked by another receiver |
| A scan not ended in 10 s is stopped; more results than one read takes | — | not tested on the board (`tests/bcm_fmac_host.rs` only) |
| The polls go on after the scan | no `POLL FAILED` in the 105 s after; no event came, nothing being joined | seen once |

## The Wi-Fi's firmware supplicant on the board (100004-MOB-0015, phase 2b)

The same board and card; a bench build of `bcm_fmac` (not committed: phase 2a's driver and, after it, a check that
asks the firmware and sets back what it set; SHA-256 `36eb345df53f6826ec77798717bb55c616f19f93f44eb6a93baf6f34c009ddc8`)
replaced over the link, once, on 2026-11-30. Nothing joined; the PMK a dummy (bytes 0x00 to 0x1f). The log lines are in
the issue.

| Statement | Run | Status |
|---|---|---|
| The firmware's `cap` lists no `idsup`; it lists `sae` and `mfp` | `CHECK: CAPABILITIES ("cap"): 158 BYTES; idsup false, idauth false, sae true, mfp true` | seen |
| The firmware has its supplicant: `sup_wpa` reads 0, takes 1 and reads it back | `"sup_wpa" READ 0`, `"sup_wpa" SET 0x1: TAKEN; READ BACK THE SAME` | seen (how Linux's brcmfmac finds it) |
| `wsec` 4 (AES) and `wpa_auth` 0x80 (WPA2-PSK) taken and read back | `"wsec" SET 0x4: TAKEN; READ BACK THE SAME`, `"wpa_auth" SET 0x80: …` | seen |
| WLC_SET_WSEC_PMK takes a PMK, as 32 bytes and as 64 hex digits flagged as a passphrase | `WLC_SET_WSEC_PMK (…) WITH A DUMMY PMK: TAKEN`, both | seen: taken, not used; a handshake with it not tested |
| The firmware starts in infrastructure mode 0, `roam_off` 0, `wsec` 0x200, `mfp` 1, `wpa_cap` 0x8c | `WLC_GET_INFRA 0`, `"roam_off" READ 0`, `"wsec" READ 512`, … | seen; `bcm_fmac` now sets infrastructure mode 1 and `roam_off` 1 at start (not run on the board) |
| `bcm_fmac` serves `wlanfm.wit` 1.0 (NET's draft): scan, join, leave, events, frames, country | — | superseded: the next run |

### Phase 2b under `wlan` (2026-12-02)

**The configuration:**
- the board and its card of `fast-test` 7a0af44dc654 (slot A);
- the firmware, NVRAM and CLM blob put again over the link;
- slot B: the release of `claude/MOB-h5-bench-wifi` b53a6fd03 (`main` 9324d1878 with 100004-MOB-0015's server, 100004-NET-0103's `wlan` side and 100004-KRN-0318's grant), put by `scripts/link_update.py` and run on trial three times, each refused after 600 s for want of the Effector server;
- on the last two, `bcm_fmac` of 375cc2761 and a bench-only `wlan` with a 256 KiB stack replaced over the link (not verified, until the next boot).

The log lines are in the issue.

| Statement | Run | Status |
|---|---|---|
| `init` writes mmc1's module clock (100004-KRN-0310) and `bcm_fmac` runs mmc1 at 12.5 MHz | `REGISTER +0x8C: 0x8002000E -> 0x8100000B`, `CARD CLOCK 50221287 HZ UNDIVIDED (TIMED), DIVIDERS 79 TO IDENTIFY, 2 AFTER`, `UP IN 519 MS` | seen on three boots of the bench |
| `bcm_fmac` serves `wlanfm.wit` 1.0 on the endpoint `init` lends it, and `wlan` takes it as its FullMAC radio | `SERVING idl/wlanfm.wit 1.0.0 ON SLOT_SERVICE`, `[WLAN] FULLMAC RADIO …`, `COUNTRY 00 FROM THE STATION …` | seen |
| A scan through the station: `scan`, `scan-done`, `results` | `mindlink run wifi scan`: 9 networks | seen with 375cc2761's `bcm_fmac` and the bench-only `wlan` stack; refused (`invalid`) before 375cc2761, and `wlan` faulted on the results with its 64 KiB stack |
| `join`, `leave`, a link's events, frames, a TKIP group | — | not tested on the board: no network is remembered there |

## What exists before the board, and what it is evidence of

| Statement | Evidence | Of what only |
|---|---|---|
| The kernel's reader takes the GIC, the timer, PSCI, four CPUs and the 16550 console from Linux v6.12's tree of this board | `tests/fdt_host.rs` (`the_orange_pi_zero_plus2s_tree`), `tests/nodes_host.rs` | Linux's tree, not U-Boot's copy, on the host |
| The card's layout: U-Boot at 8 KiB, the partitions from 4 MiB, the volumes read whole | `tests/board_image_test.py` | the card's bytes, made on the host |
| The card's U-Boot sets `PA9`, the Wi-Fi module's WL_REG_ON, high at its preboot, after the LEDs (100004-MOB-0017) | the built `CONFIG_PREBOOT`, checked by `scripts/board_uboot.sh`; the bytes pinned in `scripts/boards.toml`; `tests/board_image_test.py` for the entry | the firmware's settings, built on the host; the pin's level never measured |
| The card's tree has HCI2 and HCI3 (`ehci2`, `ohci2`, `ehci3`, `ohci3`) `okay`, and nothing else in the firmware changed (100004-MOB-0019) | `scripts/board_uboot.sh` reads the four nodes' status in the built firmware's tree; two builds in two cache directories gave the same bytes (`d9f7287f…`, 761253 bytes), and against the firmware before them only those four statuses differ; `tests/board_image_test.py` for the entry | the firmware build was tested on the host. For the installed tree and both active ports see [boot 117](#boot-117-on-2026-12-29) |
| The card's tree also has the codec (`codec`) and the IR receiver (`ir`) `okay`, the receiver's default pins PL11's group `r_ir_rx_pin`, and nothing else in the firmware changed (100004-MOB-0020) | `scripts/board_uboot.sh` reads the six nodes' status and the receiver's `pinctrl-names` and `pinctrl-0` in the built firmware's tree; two builds in two cache directories gave the same bytes (`a31bb52b…`, 761285 bytes, the firmware pinned now); against `d9f7287f…` the SPL, U-Boot proper, BL31 and the environment are the same bytes, and the tree, its phandles mapped by node path (68 of 111 renumbered by dtc for the new reference), differs only in those two statuses and two pin properties; `tests/board_image_test.py` for the entry | the firmware, built on the host; the nodes in the kernel's table and the drivers on them not seen |
| MIND Core boots to the shell under U-Boot's UEFI at EL2 on four Cortex-A53 | the CI group `aarch64: the board from a device tree, under U-Boot` | QEMU `virt` only (MC-12.1) |


## 2026-12-07: slot update, display and IR

**Configuration:** the maintainer's Orange Pi Zero Plus2 H5, its existing SD card, firmware and expansion board, Lenovo P24h-10 over HDMI at U-Boot's 2560x1440, FTDI UART on LEG9 COM16 at 115200; AP6212 Wi-Fi on channel 8. The PCB revision, whole-card hash and firmware banners were not recaptured. No firmware was rewritten. Release **202612071704**, source **541283cda21d62c8916b71ef6b3f87907e1982af** (`main` 1ce4c4de3 plus DRV-0125 loop 409e9307a and DRV-0124 volume keys 54f690f8d), built on LEG9. Bundle SHA-256 `c0d645e79273d4f7306cccdbe51a3fc87586eab8bb5496884382f7d6b00dc9fb`.

Effector operation `20261207170629.683280336_005814` completed with slot A confirmed, B retained. `init` confirmed at 42.093 s, 35 s after ready; the on-disk record followed at 43.259 s. The boot is `log:/boot0106.log`, initially collected by `20261207171715.515521964_005817`: 45938 bytes, SHA-256 `8ab031111bc30447386cb96fb029ff2abd95532d665382339ec936892762a9a0`.

The display's lines, with log prefixes omitted:

```text
U-BOOT'S SCAN-OUT TAKEN AS IT IS: 2560X1440 FROM 0x5e000000, PITCH 10240, XRGB8888
THE TCON SCANS 1481 LINES, 1440 SHOWN, START DELAY 30, A LINE EVERY 11332 NS (59.587 HZ, MEASURED)
2 BUFFERS OF THE REGION OFFERED TO THE COMPOSITOR (DISPLAY.WIT 1.6), 2560X1440 PITCH 10240: TAKEN
FIRST FLIP: BUFFER 1 SCANNED AFTER 1 FRAME STARTS, IN 15786 US
```

Ten successive 60-second reports: **3344, 3417, 3482, 3453, 3421, 3452, 3468, 3443, 3416, 3408** flips taken; **zero missed** in each. Longest reported wait across them: **58597 us**, at most one observed frame start. The intervals include console activity and four network transfers; they are not a moving-window tearing test. The shell screenshot was collected by `20261207171716.032426141_005818`; `wm`, launched from the shell, by `20261207172707.138979778_005826`. A direct `link run wm` ended with `NO SYSINFO`; the ordinary shell launch worked. The maintainer subsequently reported that tearing remains when moving windows. The visual acceptance criterion failed; the flip counters do not override that observation. The six `display-test` colour flips remain untested. The 17:32 UTC combined landing request was withdrawn at 18:45 UTC.

**IR receiver, the same release:** `init`'s R_PRCM/R_PIO writes and the CIR/R_PIO shared-page grant precede `sunxi_ir` at 5.262 s: `RECEIVING; IR CLOCK 8000000 HZ`, sample 8000 ns, packet end 20480 us, polled every 10 ms, NEC/RC-5/RC-6. The driver reports no `data/input/ir.conf` at 5.412 s. This startup log alone establishes configuration. The later physical LED-strip remote reception is recorded below; taught-key and volume/mute delivery remain untested.

### Playback follow-up on the same H5 release

On 2026-12-07 at about 18:46 UTC, the maintainer confirmed a speaker or headphones connected. Three owner-link runs completed with status 0 and `DEVICE=true RATE=48000`: `beep 440 500`, `beep left 440 1000`, `beep right 880 1000`. Volume was temporarily lowered from unmuted 100% to quantized 29% (-33 dB), then restored to unmuted 100% without another playback. Software completion does not establish sound at the jack or the physical channel order. The later listening result is recorded below; physical channel order and microphone remain pending ([DRV-0123](../../../issues/100004-DRV-0123-the-h5s-audio-codec.md)).

### Interrupted diagnostic update

Three later deliveries of the 33011896-byte diagnostic release 202612071900 failed with `upload` without activating it. The board remained on confirmed release 202612071704. The serial evidence shows TCP stalls, Wi-Fi loss/rejoin and the agent's deliberate restart after 300 s without a server answer; no crash is inferred. [The timings record](../../boards/2026-12-07-h5-timings.md#later-long-transfer-failures) gives the exact operations, times and limits. The initial successful short transfers are not evidence of long-transfer stability.

### Audible tones confirmed by the maintainer

Still on H5 release 202612071704, source 541283cda21d62c8916b71ef6b3f87907e1982af, the requested repeat ran `beep 440 1000`, `beep left 440 1500` and `beep right 880 1500`, with one-second gaps and volume quantized to 52% (-22.50 dB). All three completed with status 0 at 48 kHz. The maintainer heard the tones and explicitly did not check the sides. The attached output is a speaker or headphones on the expansion board; its model is not recorded. The original unmuted 100% was restored. Audibility is confirmed for this setup; physical channel order, distortion and microphone capture are not. No recording was made.

### Physical LED-strip remote reception

The maintainer pressed buttons on the remote of a multicolour LED-strip controller. On the same H5 release 202612071704, `sunxi_ir` logged fourteen unique `NO KEY FOR necx` codes with address 0x00ef: 0xef04, 0xef05, 0xef06, 0xef08, 0xef09, 0xef0a, 0xef0c, 0xef0e, 0xef10, 0xef0d, 0xef01, 0xef00, 0xef12, 0xef16. The remote's model and button labels were not supplied. This establishes physical reception and decoding of those presses; it does not establish a complete remote inventory, repeat/hold behavior or application key delivery. No mapping was installed. The earlier cable-injected F7 only validated the `keys` observer and is not IR evidence. See [DRV-0124](../../../issues/100004-DRV-0124-the-h5s-ir-receiver.md).


## 2026-12-08: resumption and sleeping display polls

Own branch `codex/100004-DRV-0125-h5-tearing`, source `51ea90c03c598c47d93ef9efef6dc8c5f8d6846e`, includes EFF-0037, MOB-0022's bounded TX loop/backpressure meter, and DRV-0125's sleeping load polling. Built on its own branch and merged into fast-test before tests, never built or tested there. Release **202612080419** is confirmed in slot B; previous **202612071704** remains in A.

The deployed server delivered a 33,029,568-byte signed bundle despite a closed HTTP connection: the new agent resumed from gateway-confirmed offset 19,595,264, the original whole SHA-256 matched, and the updater installed 127 files / 32,765,920 bytes. Operation `20261208042240.173472846_005855` completed with slot B confirmed. [EFF evidence](../../validation/2026-12-08-effector-incoming.md) contains the hash and native x86/aarch64 integration results. A real resumed update is demonstrated; independent heartbeat during download and a stable radio link are not.

On the previous boot, ping during that download lost 8 of 20 packets, with replies 12.324/295.608/835.905 ms minimum/mean/maximum. The new radio meter is now deployed, but its idle zero-error counts do not diagnose that load. The card still uses the no-ring path.

With wm background on console 1 and `keys` foreground on console 2, comparable ~20-second idle-ping intervals changed `sunxi_display` from 4,600,412 system calls and 298 CPU ticks to 13,846 calls and 7 ticks. These are process counter differences, with `ps` overhead at the interval edges; no strict CPU guarantee is asserted. Both intervals received 20/20 pings (mean 18.955 ms before, 20.487 ms after). The driver continues flips and records observed TCON lines, but the user has not repeated the physical tearing check. A smooth display is still not claimed.

Hot replacement before the slot update refused scan-out adoption because init had not passed `fb=`. The old release was restored by a normal H5 restart; no zero-activity sample from the refused driver counts as a performance result. [Audit](../../../issues-audit/2026-12-08-h5-display-restart-audit.md) records the missing Observe grant to init's early physical-map read and the request to KRN.


### Later December 8: trial journal deployed

Release **202612080506**, combined source **3d5312f924737321a269ccf46cff2812425babb5**, confirmed in **slot A** by operation `20261208051336.899681328_005877`; previous B202612080419 retained. The operation ran 05:13:46.132–05:21:14.187 UTC. Bundle 33,035,568 bytes, SHA-256 `f810aa38d1eb346fbe536d5663741734876b7a7e929dc0001d6dd09eaf354c0d`. The agent recovered 58 saved results on trial without writing its journal, then logged compaction only after init confirmation (heartbeat accepted 33 s after READY). See [EFF-0038 validation](../../validation/2026-12-08-effector-trial-journal.md).

During the preceding download on release 202612080419, two separate 20-ping windows received 40/40 replies: means 88.832 and 142.267 ms, maxima 269.527 and 338.137 ms. TCP nevertheless reported a 7,778 ms receive stall. The new radio meter showed 668/892 RX queue pauses with up to 8 held, no chip queue drops/sequence gaps/credit or flow refusal/poll errors; netstack skipped 1212/1887 card visits by its fairness budget. Those netstack frame counts are TX, not RX. Actual losses in WLAN's separate 32-frame queue remain unmeasured. [NET request](../../../issues/requests-NET.md#h5-no-ring-receive-draining-under-the-card-budget-mob-2026-12-08) records its consume-before-capacity source path and required diagnostics. This is not a stable-link claim.

After reboot, the display again takes 2560x1440 and both flip buffers; wm was restored on console 1. Screenshot operation `20261208052950.693770708_005879` returns its desktop (a 1280x720 scaled PNG). No new physical tearing or stereo/microphone check was made.


## Microphone and stereo listening, 2026-12-08 18:19–18:21 UTC

Release 202612080506, source `3d5312f924737321a269ccf46cff2812425babb5`, same H5 and expansion board, attached **speakers**. The maintainer heard `beep left 440 2000` on the right and `beep right 880 2000` on the left, with pulsing. Those speakers/cables were not checked on a known source, so the driver is not yet established as the cause of inversion. Beep's 100 ms chunking independently produces 6.667 ms gaps in the codec model; the aligned-stream control has no gap. This is not a hardware fix.

With explicit readiness and an announced lead, `listen 5` captured 240000 frames (5000 ms), peak 32768, RMS 1259, zero capture overflows, then replayed them. The maintainer confirmed **intelligible continuous voice**. Microphone capture/local replay passed for this setup; stereo routing and gapless beep playback remain open. Volume during the check was quantized 52%, later restored to original unmuted 100%; gain stayed 0 dB, boost off. Only text logs were archived, no speech. [Detailed audit and APP request](../../../issues-audit/2026-12-08-h5-audio-listening-audit.md).

## 2026-12-11: evidence reconciliation

The dated sections above were restored from `5b4a7cb45`, without merging its
combined driver branch or claiming its code is all in main. Wi-Fi join,
DHCP, ping and a confirmed 31 MB Effector release were already recorded on
2026-12-03 in [MOB-0022](../../../issues/100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md).
The later confirmed update and 1 MiB transfer on source `51ea90c03` are in
[the network diagnostics](../../boards/2026-12-08-h5-network-diagnostics.md).
The old host-only tables are historical evidence, not current absence claims.

## 2026-12-13: exact main, watchdog and the console

**Configuration:** the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot SPL and U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0 of May 28 2026; SDHC MID 0x28, OEM "BE", 62535680 sectors); Wi-Fi CoolNet2, channel 8; console FTDI on LEG9's COM16 at 115200, captured with a time on each chunk read; releases through Effector (agent `mind_c6011736a9a6e7b3`). Logs: the bench's archive, `logs-2026-12-13/h5/` (`boot0110.log`, `com16-wdt1.txt`, `com16-wdt2.txt`).

| Release | Source | What it showed |
|---|---|---|
| 202612130843 | exact `main` 7ffb81e37 | slot B confirmed 40 s after ready; `check` 35 passed, 0 failed, 6 skipped; `kbench`/`bench` numbers (100004-MOB-0008); `ver` (KRN-0306), `+0x8C` (KRN-0310), the firmware's USB stopped (KRN-0307), three EHCIs with their pages (KRN-0303), WPA2 join and DHCP (NET-0103), a 38.7 MB download with 0 frames dropped (NET-0109), `timed`'s set by 4 servers (MOB-0016), `PLATFORM NODES: 42` with CODEC and IR (MOB-0020) |
| 202612130903 | bench `claude/MOB-h5-bench-1213` 84be2b313 (not `main`) | the DRV-0125 flip loop offered 2 buffers and flipped; `sunxi_mmc#1` read mmc2's registers as U-Boot left them (NTSR 0, width 8) and, by an over-strict check, did not drive it (MOB-0005, fixed after) |
| 202612130947 | bench `claude/MOB-h5-bench-1213` 5d56be108 (not `main`) | the eMMC on mmc2 identified and read only: `8WPD3R`, MID 0x15, 15269888 sectors (7456 MiB), EXT_CSD 5.0; an MBR with three entries (FAT32 3356 MiB, FAT16 16 MiB, an extended one) and `eGON.BT0` at 8 KiB, the vendor's Allwinner layout; nothing written (MOB-0005). A scan through `wifi`: 5 networks (KRN-0318). The flip loop: 3371 flips a minute, 0 missed; 98 copies a minute, all with the client held (DRV-0125, KRN-0334) |
| 202612130915, 202612130933 | exact `main` 7ffb81e37, kernel built with `watchdog-test` | the trial stopped before init at 09:40:36.849; `U-Boot SPL` again at 09:40:52.893 (16.0 s); `SLOT B NOT CONFIRMED, NO TRIES LEFT`; slot A's release back (PRT-0015) |

The console's capture also holds U-Boot's `gpio: pin PA9 (gpio 9) value is 1` after the two LEDs' lines (MOB-0017), its `usb start` over `usb@1c1a000`, `usb@1c1c000` and `usb@1c1d000` with their OHCIs (MOB-0019), and the kernel's `ENTERED AT EL2` (PRT-0014). What these runs did not show: a USB device in either expansion port, a remote's key reaching a program, sound heard, the picture judged for tearing, the status LED seen still: they need the maintainer at the board.

## H5 clock observations

- **2026-12-13, configuration above**, release 202612130843, main `7ffb81e37`, slot B.
  Bench archive `boot0110.log`, SHA-256 `ba8a98b153e7f0b66a64a1270cb3736e1b80a714fc2149a51a875f0b7ec0b5f9`.
  At 0.138 s the RTC reported the previously selected 32768 Hz crystal, at 0.162 s it held
  08:53:33 UTC and at 38.167 s `timed` set 08:54:12 UTC (+305 ms, four of four agreed,
  one by NTS). This was a warm start with a valid calendar.
- **Read out on 2026-12-29**, the same H5, slot B release 202612130947, bench branch
  `5d56be108`. Boot log prefix (2 MiB), SHA-256
  `c1f3a685d3546ce533bb0f6d7108a81a19109bacd2ea019990aca11850c3bdee`.
  The crystal passed the selection check (984 ms). There was no valid calendar.
  Six DNS timeouts at 84.268–99.286 s left the time service without a usable server.
  The serial log (SHA-256 `cfa92303a52979c1a7f9e67f5b4c38608d5ee9b5a10b3a59d39db47ee7186344`)
  still showed that condition at 953381.657 s uptime. The operator set UTC through
  UART0 at 15:16:05 UTC and Effector was back by 15:16:34 UTC without restarting.
  This recovery used a trusted local clock. It does not establish unaided cold boot.

## Boot 117 on 2026-12-29

One Zero Plus 2 H5 on the existing test card. The slot A bundle
202612291559 from `77b510159993` has SHA-256
`d44b678493edf846fed0fe91617ac82235113e3c9140d7b498310d8663d5dd76`.
The full card and firmware hashes are unknown. The first attempt at
updating the previous slot timed out after a restart around the time the
modem was plugged in. No cause for that restart was established.

- Serial boot excerpt SHA-256
  `389fbdc08bf85786dd6423c2749c8c92acbc5e0fc93cc941043ff970a9b22229`.
  HCI2 and HCI3 were running under U-Boot. Both were halted, with
  their OHCIs reset, before MIND used EHCI nodes 11, 13 and 15.
- Boot log through slot confirmation, SHA-256
  `9f5f661e237cf9918ae6d6b62e736b9aebce415cbf40c3089466020051daffcc`.
  Three EHCI/OHCI pairs started. EHCI 1 found 05e3:0608 and through
  translator port 4 the 222a:0001 touchscreen. EHCI 2 found 2c7c:0125.
  TWI0 binding was refused because the node was disabled. The RTC
  retained UTC on its crystal across the restart. At 38.842 s timed
  applied −324 ms (three of four servers, one NTS). The updater confirmed
  slot A with fallback B at 43.201 s. Cold power loss was not tested.
- Hardware report hw0117.txt SHA-256
  `f4477c3b62602fb9c6c708bc38882ed77617a38578e93960e7bca20b23dea049`.
  Four of four CPUs started. The reported MIDR was 0x410fd034,
  REVIDR 0x180 and CTR_EL0 0x84448004.
- The [physical touch sequence](../../boards/orangepi-zero-plus2-h5.md#expansion-hub-and-touchscreen-2026-12-29)
  was recorded in the previous boot with a replacement driver.

## Direct input and a one-boot TWI0 on 2026-12-29

- Boot 117 after restoring the release USB host. UART capture SHA-256
  `8345f0360eb3b6120f3dd78195495dcf9dc85548e818e8f5343cfe9bf33aacc3`.
  Removing the hub produced a failed interrupt (4A) and removal of both
  HID handles. At 1560.298 s EHCI 1 handed the directly plugged full-speed
  digitizer to OHCI 1. Both HID endpoints were polled at 1560.495 s.
  A 52-byte report at 1567.071 s and successful press and release
  at 1567.071 and 1567.151 s establish direct input. The release
  driver did not log intermediate coordinates.
- Boot 118, same card, confirmed slot A 202612291559, `77b510159993`.
  Serial capture SHA-256
  `8e8553098b7f670fd1a95f6bc4ad3fab744974c60fcf336d70f4fa65fcc31c39`.
  U-Boot 2026.10 and TF-A v2.15.0. The [RAM-only tree change](../../../hwdocs/gy-521.md#one-boot-with-an-empty-header)
  enabled TWI0. The installed firmware is unchanged. U-Boot saw two
  devices including the root on each of usb@1c1c400 and usb@1c1d000.
  The kernel halted the EHCIs and reset the OHCIs. Of 42 nodes the
  three EHCI nodes were 11, 13 and 15.
- Effector boot log SHA-256
  `3f771b5525b2e36da0d1eab0d3697b1c8c6c247ac0b31736d14e1eaf7dfbcf77`.
  EHCI 2 found 2c7c:0125 at 1.025 s and OHCI 1 found 222a:0001 at
  1.160 s. The digitizer was bound at 3.376 s. At 5.146 s the empty
  header scan finished with no replies. At 36.795 s timed applied
  −315 ms (four of four servers, two NTS). Effector accepted boot 118
  and delivered this log. No attached I2C device or display was tested.

### Direct glass disconnect during boot 118

The operator drew a slow stroke, held a finger while removing the USB
plug and tapped again after reconnecting. A live replacement of usb_hid
from `8c4109683` counted coordinate changes, with ELF SHA-256
`8affb279a767bf16a59b0cc6a28296d815ebfe22579e9ba808ee268da69fae50`.
OHCI 1 reported condition 5 on both interrupt endpoints at 294.504 s.
Both interfaces went away. At 304.010 s EHCI noticed insertion. At
304.195 s OHCI enumerated 222a:0001. Polling resumed by 304.204 s.
No first report appeared on endpoint 81 in this run, including before
removal. There was no recorded DOWN to release and no measured movement.
The log does not distinguish silence at the adapter from a failure in
the host path. The boot 117 press/release remains a separate observation.

The original usb_hid was restored at 1419.854 s, the touchscreen was
identified at 1419.870 s and the temporary executable removed at 1423.090 s.
Serial log SHA-256
`d15f881e9a2fdcbcacee2bf5c9b8883b089371bd707d23d2410151c04f761f84`.
Repeat first with an untouched cable, then compare the hub and the direct
port on the same boot. Require a nonzero movement count and an explicit
release on removal before considering the stuck-button test complete.
