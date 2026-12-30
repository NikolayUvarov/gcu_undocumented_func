# 205-DRV-0141 — the A733's AIC8800-family Wi-Fi over SDIO

**Type:** driver (a new Wi-Fi driver) · **Owner:** `DRV`, delegated to MOB for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09; Codex's session until 2026-12-14, the Claude session since 2026-12-16); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** in progress (2026-12-23: NET's three conditions on wlanfm 1.1 met on the branch, host-tested; 2026-12-19: joined the maintainer's WPA2 network in MIND on the board, DHCP, a ping of the gateway and Effector over Wi-Fi, five bench boots under 205-KRN-0400; both bands from files kept on the board, evening of 2026-12-19; recovery after the access point goes away seen on 2026-12-20) · **Blocked by:** nothing; NET accepted wlanfm 1.1 for both radios on 2026-12-16 and KRN init's part ([205-KRN-0400](../issues-done/205-KRN-0400-init-gives-wlan-the-a733s-aic8800-as-its-fullmac-radio.done)) on 2026-12-20, each with conditions, met below · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** D, H · **Constitution:** MC-1.5, MC-5.1, MC-11.9, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 1 (2026-12-11). Vendor SDIO IDs c8a1:0082 and c8a1:0182 sit on the SDIO host at 0x04021000, SPI 162. That host is separate from the microSD controller of 205-MOB-0025.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the SDIO transport and the exact chip and firmware protocol.
- Deliver the firmware as AGENTS.md says for proprietary files: fetched into `proprietary/`, checked by SHA-256, copied onto the disk, never committed. Record its source and licence.
- The station side is NET's `wlan`, over `wlanfm.wit` if the chip is FullMAC (as `bcm_fmac`) or `wlanhw` if not. Country policy with NET: Uzbekistan, from the owner's verified catalogue.

## Acceptance criteria

- [x] On the board (MC-12.1): a scan; a join to the maintainer's network with the PMK kept as `wlan` keeps it; DHCP; and recovery after the access point goes away. (2026-12-19: scan, join, DHCP; 2026-12-20: recovery, twice, by `wlan`'s own automatic join.)

## Identification checks on the host, 2026-12-13

Branch `codex/205-DRV-0141-a733-sdio` at `c8c3949fe` passed 7 AIC,
4 A733 binding, 27 sunxi_mmc and 20 sunxi_sdio host tests. Both
saved device trees passed the binding check. Submitted for landing at
20:26 UTC. Neither a native scan nor a connection has been observed.

## Radio qualification, 2026-12-13

The saved Ubuntu boot log identified AIC8800D80, revision 0x07,
subrevision 0x82 and the U02 firmware names. The two class 07 functions
on Linux mmc2:390b were 1 (c8a1:0082, aicwf_sdio) and 2 (c8a1:0182,
aicbsp_sdio). The Linux index is assigned at runtime. The device tree
names controller SDC1, PG0 for clock, PG1 through PG5 for data and
command, PM0 for host wake and PM1 for WLAN enable. PM2 resets Bluetooth.
The two 1.8 V supplies are shared. Do not reuse the SD slot's clock or
voltage profile.

- `common/a733_sdio.rs` checks the distinct radio page, interrupt, pin
  references, CCU and both consumers of the shared rails against the
  device tree and platform table. No control register is changed.
- `aic8800/src/identify.rs` uses the existing Allwinner SDIO layer to
  read function zero after card selection, checks both function classes
  and walks each function CIS with a range and tuple limit. Only the
  ordered identity pair qualifies. This does not establish the silicon
  revision needed to choose firmware.
- The binding and discovery are for model and capture tests. No startup
  grant, radio power sequence, firmware load or association is wired in.
  Confirm the actual CIS, revision, clock and pins before enabling either
  function. Check cold boot, Bluetooth coexistence, power loss and reset
  separately. Keep the current microSD service unchanged.

## Discovery before firmware load, 2026-12-13

After trial 14, the SD Ubuntu on this board reported SDC1 on PG0–PG5.
The first attempt at 400 kHz timed out on CMD52 and CMD5. The next
power-up around 7.10 s reached RCA 0x390b. The two functions matched
the IDs above. Sysfs showed OCR 0x00300000. The host reported no vmmc
or vqmmc consumer and a manually set OCR. Its ios display of 3.30 V
does not measure the radio supplies. Both rfkill regulators reported
enabled at 1800000 uV. Never infer the rail settings from OCR.
The Bluetooth controller appeared under UART1 (ttyS1). No reset was
requested. The later 400 MHz module and 200 MHz four-line SDR104
settings in Linux followed tuning. They are not startup values.

`aic8800/src/discover.rs` joins the existing polled controller and SDIO
selection to the D80 identification code. It requires init to qualify the
separate page, pins, both rails, reset ownership and effective card clock.
The first model assumes the v5p3x revision used in the board SD profile.
Check SDC1 separately on the board before using this assumption. The
probe refuses an active host and an unrepresentable divider. It keeps
one line and identification speed for both CIS reads. Selection includes
the common SDIO reset. No rail operation, function enable, CMD53,
firmware, boot-image change or association is part of this model.

The input rate is the effective card rate with CLKCR divider zero,
after any SDR prescaling. The v5p3x SD model divides that by `d + 1`.
The shared SDIO model divides by `2d` for positive dividers. With a
12 MHz input, the previous divider 15 gave 750 kHz in the first model.
Use 29 to stay within 400 kHz under both models. The eight-bit field
now limits the input to 102.4 MHz. Refuse higher rates before any
controller access. Confirm the SDC1 rate and divider on the board
before connecting this code to init.

## Driver, init candidate and firmware fetch, 2026-12-16

On `claude/205-DRV-0141-a733-wifi` (Claude session; Codex's `codex/205-DRV-0141-a733-sdio` merged in). Host tests only:
nothing here has run on the board yet (MC-12.1).

- **Protocol layers** (`aic8800/src/bus.rs`, `msg.rs`, `fw.rs`, `scan.rs`, 494673e47) are written from the GPL Linux
  drivers' interface (`orangepi-xunlong/linux-orangepi` 3de7a14a, `aic8800_bsp` and `aic8800_fdrv`), read for
  register numbers, message IDs, layouts and sequences only. `hwdocs/aic8800.md` records them and what only the
  board can answer. `tests/aic8800_proto_host.rs`: 31 tests against a model of the chip side, with made-up images.
- **The service `aic8800`** (`aic8800/src/main.rs`) runs these stages:
  1. selection on one line at identification speed, and both functions' identities (Codex's model, now with an
     explicit rail state);
  2. four lines at divider 1;
  3. the firmware load from `data/firmware/aic8800d80/`, each file pinned by size and SHA-256;
  4. the radio's start;
  5. one passive scan per band. Every channel is listen-only, so the radio sends no frame.

  It stays running after any outcome. `tests/aic8800_host.rs` (7) still passes.
- **init's part, a candidate for KRN** (1c2014038, 1ff14d582). It binds SDC1 on Codex's checked tuple. It sets
  SMHC1's clock and gate, PG0..PG5 and PM1 (WLAN_REG_ON) to the values the board's Linux shows, read on
  2026-12-16, by masked writes it reads back. Then it lends SDC1's page and a reader. PG6..PG9 (UART1) and PM0/PM2
  are not touched. `tests/a733_mmc_host.rs` checks the masks and the order.
  - **The rails are not read by MIND.** Linux shows AXP8191 0x21 = 0xBE (BLDO5 and CLDO1 on) and 0x2E = 0x2F = 0x0D
    (1.8 V). The driver is told `rails=retained` and says so in its log.
  - The image `aic8800` is handoff 50 on this branch only.
  - [KRN message](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/internal-dev-messages/KRN/2026-12-16T0435Z-MOB-a733-sdio-init-candidate-for-drv-0141.md).
- **Firmware.** `scripts/firmware/aic8800d80.py` reads the six files from Orange Pi's
  `Orangepi4pro_1.0.6_ubuntu_jammy_server_linux5.15.147.img` (SHA-256 `a6560092…9c10`) through debugfs, or from a
  copy of the board's `/lib/firmware/aic8800d80`. It checks each one and puts them in `proprietary/` only.
  `THIRD_PARTY.md` names the source. The sizes and SHA-256s match between the image and the pins.
- **The handshake.** The firmware has no supplicant: Linux makes the 4-way handshake on the host, and installs
  keys with `MM_KEY_ADD_REQ` (see `hwdocs/aic8800.md`). `wlanfm.wit` 1.0 assumes the firmware's supplicant, so
  NET was asked to choose between a `wlanfm` 1.1 and a driver-side handshake
  ([message](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/internal-dev-messages/NET/2026-12-16T0438Z-MOB-wlanfm-for-a-fullmac-radio-without-a-firmware-supplicant.md)).
- **Timed return.** `tools/a733_firmware/package_native.py --trial` packages slot A on trial with one try. Unless
  the Effector server accepts the agent, init or the kernel restarts the board, and the spent one-shot gives
  Ubuntu (5e5058709). It is not yet run on the board.

## The first board run, 2026-12-16 (shared window, image d21bbb077)

One MIND boot, 10:37–10:49 UTC, under the maintainer's word to MOB of 2026-12-16. The logs are private, on LEG9 in
`~/.local/share/mind-bench/a733-window/cable-log-*.txt`.
- **What the firmware left.** init found SDC1 unclocked and in reset, with its pins unset:
  `[INIT] A733 SDC1 FOUND: CLOCK 0x0, GATE 0x0, PG 0xFFFFFFFF, PM 0xFFFFFF, PM DATA 0x0`.
  - init's setup took (5.221 s).
  - The driver then refused the controller: `SDC1 NOT IDLE OR NOT V5P3X (Controller)` (5.247 s). It made no CMD5 and no
    scan.
- **The cause.** Read read-only from Ubuntu afterwards (11:12 UTC): SDC1's revision register (+0x300) is 0x04050530.
  The driver expected 0x02050530, the SD slot's. The ID is a different revision of the same v5p3x controller.
- **The fix,** on `claude/205-MOB-0023-a733-bench-1216b` 4535a6326:
  - both revisions are taken, and any other refusal logs the words read;
  - init also opens MSI-lite1 (CCU +0x59C), the tree's `mmc_msi_lite` for SDC1, as Linux has it (0x00030001).
  - Not yet run on the board.
- **205-KRN-0388 and 0389** (KRN's review of the init candidate) are done on the same branch, 9485239aa and 3fbf38d82:
  - the firmware comes in a read-only scope of `data/firmware/aic8800d80`;
  - a second `sunxi_i2c` instance runs on S_TWI0 for the AXP8191, read only, three registers;
  - init reads BLDO5 and CLDO1 before it touches SDC1, its pins or WLAN_REG_ON, and the driver reads them again
    before CMD5;
  - the `aic8800` link.conf word went with 0389.
  - Host tests only (MC-12.1).

## The bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 11:51–12:02 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`, code 6b05aabe2. ISO before seeding `52c977ab…f9b6`, seeded privately with the
owner ID, the firmware and `autorun-display.msh` (`949f66a1…b42b`). Not on trial, returned over effector485. Logs and
files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b/`. Evidence for this board, this image and this
boot only (MC-12.1).

- **Rails, read by MIND.** `sunxi_i2c#1` came up on S_TWI0 (4.991 s). init read `AXP8191 SWITCHES 0xBC, BLDO5 1800000
  UV, CLDO1 1800000 UV` (5.061 s), before it touched SDC1. Linux had read 0xBE.
- **SDC1 setup.** `SDC1 FOUND: CLOCK 0x0, GATE 0x0, MSI-LITE1 0x30001, PG 0xFFFFFFFF, PM 0xFFFFFF, PM DATA 0x0`; the setup
  took (5.317 s). MSI-lite1 was already open.
- **The driver's own rail read failed.** It got `Err(Invalid)` from its client of `sunxi_i2c#1`, three tries, at
  5.339 s and after each restart. init's read through the same badge had worked. Not yet explained: a reply refused
  at the call (the client's `SysError::Invalid`), not a bus error.
- **Three restarts of `aic8800` over the cable** (`replace`, unverified, until the next boot), with diagnostic builds.
  A restart does not run init's SDC1 setup again: WLAN_REG_ON is not pulsed again.
  1. 192 s: the rail read failed as above.
  2. 294 s: init's rail values were taken. `SDC1 FOUND: REVISION 0x04050530 … NTSR 0x81710000; IDENTIFICATION
     DIVIDER 59 FROM 24000000 HZ`. The card was selected (CMD5, CMD3, CMD7, the CCCR and the common CIS read), then
     refused: `IDENTIFICATION FAILED: Identity(Identity)`. Neither function's CIS MANFID was the pair Linux shows
     (c8a1:0082, c8a1:0182). That build did not yet say what it read.
  3. 401 s and 434 s: `SELECTION FAILED: Fault(Probe … rint 256/260)`. CMD5 got no answer after the earlier selection,
     five tries 300 ms apart.
- **Not reached:** CIS identity, firmware load, radio start and scans.
- **Next.**
  - A boot whose first start runs the build of 3f6199247: it says each function's class and CIS MANFID, and goes on
    for an AICSemi card.
  - Find why the driver's I2C call is refused.
  - A card left selected needs WLAN_REG_ON pulsed again: a restart path that asks init for it, or a reset in the
    driver's grant.

## The second bench boot of 1216b, 2026-12-16: the firmware runs

One MIND boot, 2026-12-16 12:37:47–12:55:46 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench
branch `claude/205-MOB-0023-a733-bench-1216b`, code c8c65ac1a. ISO before seeding `635c2b77…3f24`, seeded privately
with the owner ID, the firmware and `autorun-bg.msh` (`72a5821c…a913`). Not on trial, returned over effector485; the
original region was written back and verified at 12:57. Logs and files are private, on LEG9 in
`~/mind-wt/a733-notes/bench1216b2/`. Evidence for this board, this image and this boot only (MC-12.1).

- **Rails, read by the driver itself.** `RAILS READ: AXP8191 0x21 0xbc, BLDO5 1800000 UV, CLDO1 1800000 UV` (5.923 s),
  through its client in slot 6 (4f932e565).
- **Its own WLAN_REG_ON pulse.** `WLAN_REG_ON PULSED: LOW 50 MS, HIGH 100 MS (PM DATA 0x02)` at each start, the boot's
  and the restart's.
- **The card.** `CARD: RCA 0xd9c8, OCR 0xa0ffff00, 2 FUNCTIONS … MANFID c8a1:0082`. Function 1 has no MANFID tuple of
  its own (`Err(Identity)`); function 2's is c8a1:0182. Taken as an AICSemi card, function 1 as the Wi-Fi's. Then
  `BUS: 4 LINE(S) AT DIVIDER 1`, and the ROM answered: `Chip { rev: 7, subrev: 130, h: false }`.
- **The firmware, at the boot's start: not found.** `FIRMWARE LOAD FAILED: Missing(Table)`. The load named
  `aic8800d80/<file>`, and init's scope is already that directory. Fixed in 0db3bd789.
- **The firmware, after a restart with 0db3bd789** (`replace`, unverified, SHA-256 `73bab6a0…7ffac`, at 836.8 s):
  - All four pinned files read and matched: the patch table (23288 B), adid (1708 B), patch (24744 B), fmacfw
    (341212 B). Then 2880 table writes.
  - `FIRMWARE RUNNING: … IMAGE VERSION 0x06090101, BOOT STATUS 0x21, IN 1720 MS`.
- **The radio did not start.** `RADIO START FAILED: Bus(Timeout(123)); STRAY 0` (844.8 s). The first request after
  the start, MM_SET_STACK_START_REQ, got no confirm in 6 s, and nothing at all was read back. No scan ran, and no
  frame was sent.
- **Not explained yet.** The framing (header CRC-8, the dummy word, task ids), the credits and the receive decode
  match aic8800_fdrv. The difference left is timing and state: Linux's fdrv sends its first message well after the
  start, once its probe has set function 1 up again (block size, enable, byte mode off, wake 0x11, 5 ms, the sleep
  register's 0x10).
- **Next** (one restart in the next window is enough):
  - say the function's registers (INTR_PENDING, MISC_INT_STATUS, FLOW_CTRL_Q1) and the wake result right after the
    start and after the first request;
  - wait for the firmware before the first request, then do fdrv's function set-up in full;
  - then one passive scan per band, as planned.
- **The cable** (100004-LNK, noted for that track): the first `replace` failed with `storage failed (code 3)` when
  ram:link held 8 MB. The next one of the same name was refused with `BAD_REQUEST (code 5)`: the endpoint resumed a
  put that link's store had dropped. A new file name went through.

## The third bench boot of 1216b, 2026-12-16: the radio starts and both bands are scanned

One MIND boot, 2026-12-16 13:22–13:30 UTC (the reboot into it at 13:22:02; the cable answered at 13:22:37), under
the coordinator's conditions of that day, after the NPU agent's fourth boot. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build, with `aic8800` rebuilt at b5b1b4377
(`d9ac4b67…`) and the manifest signed again. ISO before seeding `4ac347b5…09ae`, seeded privately with the owner ID,
the firmware and `autorun-selfview.msh` (`1f76d7e0…9342`). Not on trial, returned over effector485. The original
region was written back and verified at 13:31. Logs and files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b3/`.
Evidence for this board, this image and this boot only (MC-12.1).

- **As before:** the rails, the driver's own pulse, the card, the 4-bit bus, and the four pinned files. `FIRMWARE RUNNING
  … IMAGE VERSION 0x06090101, BOOT STATUS 0x21, IN 1702 MS`.
- **Then, in aic8800_fdrv's order (b5b1b4377):**
  - 500 ms of waiting: `FIRMWARE WAIT: 0 RECORDS IN 503 MS`;
  - function 1's blocks and enable again;
  - `WAKE WORD GIVEN: SLEEP REGISTER 0x10 5 MS LATER, AWAKE`;
  - the interrupts on, then `WAKE WORD TAKEN AFTER 0 POLLS OF INTR_TO_DEVICE`.
- **The registers** were the same at each step, from the start to after the first request:
  - CCCR: IOE 02, IOR 06, IEN 07, INT 00;
  - block sizes: function 1 0x200, function 2 0;
  - function 1, 0x00..0x0A: `07 10 00 7f .. 00 00 01 00 02 00`;
  - function 2: `00 00 00 00 .. 00 00 01 00 00 00`.
- **The radio started.**
  - `FIRST REQUEST (MM_SET_STACK_START_REQ) CONFIRMED`.
  - Then `RADIO: FIRMWARE la Jul 03 2024 15:25:18 - g21266be.., MAC cc:21:9d:06:01:25, 5 GHZ true, LMAC 0x06090101, VIF 0, AWAKE true, STRAY 0`.
  - Which change mattered, the wait or the set-up, is not isolated: the registers did not change.
- **The scans, at the boot's start.** They ran, but the driver took SCANU_START_CFM_ADDTIONAL (the request's
  acceptance, 2 bytes) for the scan's end. The 2.4 GHz scan "ended" after 5 ms, and its networks were said under
  5 GHz. Fixed in 781b69c45.
- **The scans after a restart with 781b69c45** (`replace`, unverified, `7e5fe01c…`, at 434 s). Each request asked for
  a passive scan with every channel listen-only (no-IR), and no join was asked. Nothing was measured over the air.
  - 2.4 GHz: accepted `[00, 01]`; 16 networks on channels 1 to 13, from −65 to −94 dBm; 13 channel surveys; end
    `(0, 0, 16)` in 1496 ms.
  - 5 GHz: accepted `[00, 01]`; 6 networks on channels 36, 44, 52 and 149, from −60 to −82 dBm; 25 channel surveys;
    end `(0, 0, 6)` in 2877 ms.
  - `DONE: NOTHING JOINED`, 0 bad records.
  - The SSIDs heard are in the private log, not here.
- **Next:**
  - the join waits for NET's answer on wlanfm (WPA2's handshake on the host);
  - the driver as a wlanfm service;
  - a channel's 0x004f records are MM_CHANNEL_SURVEY_IND, counted now and not read.

## The join path: aic8800 as a wlanfm 1.1 radio, host-tested, 2026-12-16

The firmware has no supplicant for the station's PMK, as the POCO's WCN3990 has none (100005-MOB-0057). So aic8800
takes Codex's wlanfm 1.1 (950558ca5): the radio's host driver runs NET's `wpa` supplicant with the station's PMK.
Branch `claude/205-DRV-0141-aic8800-wlanfm`.
- **4221dd4f7** takes 950558ca5's contract files as they are, not merged.
- **8dd46fe37** makes aic8800 a 1.1 server:
  - `radio.rs`: scans, results, the join, its end, frames.
  - `data.rs`: the host descriptor out; 802.11 MPDUs in, with the RX header and LLC/SNAP.
  - `serve.rs`: wlanfm on SLOT_SERVICE when init gives an endpoint there.
- **The join, all or nothing:**
  1. SM_CONNECT_REQ with the host's control port, to a WPA2-PSK CCMP network (or an open one) the last scan heard.
  2. The access point's EAPOL frames go to the supplicant.
  3. Each answer is sent and its transmit confirm awaited before any key.
  4. Both keys go in with MM_KEY_ADD_REQ, each confirmed; then ME_SET_CONTROL_PORT_REQ; only then link-up.
- **Its end:** a leave, a refusal, a timeout, a deauthentication or a failed step takes the keys out
  (MM_KEY_DEL_REQ), disassociates where associated, and wipes the PMK and the handshake. A cleanup the firmware does
  not confirm leaves the radio refusing joins.
- **Fixed on the way:** SM_CONNECT_REQ's control-port type now goes big-endian, as Linux copies cfg80211's `__be16`.
- **Host tests:**
  - the radio, 12: genuine EAPOL with `wpa`'s test authenticator, on the shared chip model `tests/aic8800_chip.rs`;
  - the protocol, 32; aic8800_host, 8; `wpa`, 11; `dot11`, 38;
  - the crate's aarch64 build.
- **Not run on a board.** No credentials were read.
- **Questions for NET** in `ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md` on
  internal-dev-messages:
  - the answer-before-keys order;
  - no group key counter in MM_KEY_ADD_REQ;
  - deauthenticated or disassociated;
  - a join to an unheard BSS;
  - the TKIP group;
  - where the PMK lives;
  - roaming;
  - the country.
- **KRN:** init's wlanfm endpoint for aic8800, and wlan's client of it, on the A733.
- **The maintainer's join** is `~/.local/share/mind-bench/a733-wifi-join.sh`, which reads his file. It is not run, and
  it needs an image with KRN's part.

## The boot image's own driver scans both bands, 2026-12-16 (the display boot)

One MIND boot, 2026-12-16 14:18–14:20 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` rebuilt at
542180b98 and `aic8800` at 781b69c45, the manifest signed again; packaged at 5b6c7bb8d with the link words
`npu-identity` and `a733-720p`. ISO before seeding `52f2ff08…2ccd`, seeded privately with the owner ID, the firmware
and `autorun-selfview.msh`. Not on trial, returned over effector485. The original region was written back and verified
at 14:21. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b4/`. Evidence for this board, this image and this
boot only (MC-12.1).

- `aic8800` at 781b69c45, from the image itself without a replace: the radio started (same MAC and firmware).
- 2.4 GHz: 18 networks, 13 channel surveys, end `(0, 0, 18)` in 1497 ms.
- 5 GHz: 7 networks, 25 surveys, end `(0, 0, 7)` in 2880 ms.
- Passive, nothing joined.

## The join on the board, 2026-12-19 (205-KRN-0400's bench boots)

Five one-shot MIND boots of the Orange Pi 4 Pro, 2026-12-19 14:23–15:12 UTC, under `board-a733.lock`, staged over SSH
and the Ubuntu agent, each returned with MIND's own Effector `exec reboot` (the cable was not on the board). p3's
original region was written back and read back at 15:13 (`2f58b4fc…`); GPT and EFI files unchanged, `UOVNEXT.BIN` 512
zero bytes. Branch `claude/205-KRN-0400-aic8800-wlan`, on `claude/205-DRV-0141-aic8800-wlanfm`; the bench tree's other
programs as in bench boot 1216b. Not on trial; link word `npu-identity`; `netpolicy.txt` with `default card 2` added
in the private seeded copy. Logs private on LEG9, with the network's name replaced before anything was read. Evidence
for this board, these images and these boots only (MC-12.1).

**How the join was made without the network in any image.** The Live boot volume is read-only, and the policy's
`deliver` roots lie under `data/`, so Effector could not put a file in RAM. The image's `autorun.msh` instead fetches
the join file's two lines once over the LAN from a one-shot server on LEG9 (`a733-join-serve.py` in the bench
directory, one GET from 192.168.2.0/24 on a random path, then it exits), writes them to `ram:wifijoin.txt`, runs
`wifi join "<name>" --passphrase-file ram:wifijoin.txt`, removes the file and logs that it is gone (`true` in every
boot), and logs everything with the name replaced. The passphrase never reached a log, a message or the repository.

| Boot | Image (seeded) | aic8800 | What happened |
|---|---|---|---|
| 1 | `f359e997…` | f29c4c29a's tree | `SERVING idl/wlanfm.wit 1.1.0`; wlan `FULLMAC RADIO CC:21:9D:06:01:25, 38 CHANNELS`; join on channel 44 (5220 MHz) associated, then deauthenticated, reason 2, 4.5 s later |
| 2 | `a33a798d…` | the join trace alone | Data records came, but every one read flags 0: the AP's EAPOL message 1 (FC 0x0288, 133 bytes) was dropped each second until reason 2. First try SM_CONNECT_IND status 1, second associated |
| 3 | `cce20a7a…` | 2146fc0d9 | **Joined:** EAPOL 1 and 3 taken, both answers confirmed (`0x9`), MM_KEY_ADD pairwise and group status 0, control port open, LinkUp at 51.87 s; DHCP 192.168.2.187/24 on card 2 in 4 s; ping of the gateway 5/5, 11.5–27 ms |
| 4 | `9da3bb7e…` | 2146fc0d9 | Joined again at the first try; Effector's connection, made on card 0 before the join, stayed there |
| 5 | `46dc63f1…` | 2146fc0d9 | Joined at 13.8 s, DHCP on card 2 at 14.5 s, timed set over it at 16.3 s; **Effector connected at 23.1 s and ran over Wi-Fi**: at 199 s card 0 had sent 20 frames since 19 s, card 2 519, and the session 224 774 bytes; a health check, two log collections and the return's `exec reboot` went that way |

- **The fix (2146fc0d9):** hw_rxhdr's flags are at 48 and the RX vector's status at 36. Boot 2's records put the PHY
  channel word (band 1, 0x1464 = 5220 MHz) at 40, where the driver read the status, and 0 at 52, where it read the
  flags. With 48, EAPOL records read flags `0x00000040` (upload) and status `0x8a08…01`.
- **Also seen:** the AP's beacons come up as data records with the 802.11 MPDU flag, and are passed over; netstack
  logs `CARD 2: FRAME RING REFUSED (Invalid): A CALL A FRAME` and goes on with a call per frame (NET's).
- **Not shown:** the scan's results through `wifi scan` (the console program's lines are not in the log; the join's
  own scan found the network); recovery after the access point goes away; 2.4 GHz joins; roaming.

## The board's own join files, both bands, 2026-12-19 evening (second round)

The maintainer's answers of 2026-12-19, through the coordinator:
- Two more networks may be used: a 2.4 GHz one (channel 1) and a 5 GHz one, besides the dual-band one used above.
  Here they are "the 2.4 GHz network" and "the 5 GHz network"; their names are in no record.
- The passphrases stay on the board, on his word: «На плате они должны остаться, чтобы она могла подключиться сама
  после перезагрузок».

**How.**
- The three join files are on the board's Ubuntu disk, root-only: `/root/mind-wifi/`, dir 700, files 600, copied over
  SSH and checked by hash.
- At staging, `inject-join-on-board.sh` (bench directory) copies the image built on LEG9 into that store, loop-mounts
  its boot volume, and puts the files in `data/wifi/`. That copy is staged on p3 and never leaves the board.
- The image's `autorun.msh` joins from `data/wifi/` at start, with nothing from LEG9. The one-shot LAN server and its
  token are retired.
- Logs keep every name replaced.

**Limits.**
- MIND on the A733 cannot keep a network with `wifi join --remember`: the NVMe is read-only by init's word
  (205-DRV-0137, 205-KRN-0350), and a Live boot's volume is a read-only RAM copy.
- p3 is restored after each bench boot, so the stored files reach MIND only through a staged bench image.
- Request to DRV and KRN for NVMe writes, so that keystore becomes the real path:
  `ALL/2026-12-19T1837Z-MOB-request-a733-nvme-writes-for-keystore-and-wifi-remember.md`.

**Boots.** 18:50–21:30 UTC, under `board-a733.lock`, each back with `exec reboot`. After the last, p3 was written back from
the copy taken before the round (122683392 B, `1f78fdc4…`; its first 115343360 B the original region `2f58b4fc…`) and read
back; GPT and EFI unchanged, `UOVNEXT.BIN` 512 zero bytes, Ubuntu's services running. The tree is 9fa0e498d's aarch64 build, except `aic8800` as the table says.

| Boot | aic8800 | What happened |
|---|---|---|
| A, 18:50 | 9fa0e498d | 2.4 GHz network: five joins failed after the scan. 5 GHz network: joined at 726 s, channel 36 (5180 MHz), DHCP in 11.6 s, gateway ping 5/5 at 11.6–24 ms; then 25 min with no loss |
| B, 19:30 | + the scan log | The first scan heard 8 networks at 2.4 GHz, the second 19, among them the network; joined at the second try, **2412 MHz, channel 1**, DHCP at once, ping 5/5; Effector stayed on the wired card (its connection came first). 5 GHz in 0.6 s at 226 s; then 40 min with no loss |
| C, 20:17 | e4ccc6ad1 (active probe) | The first scan heard 19 networks at 2.4 GHz; joined at the **first try**, 12.6 s from boot; DHCP 18.6 s; **Effector over 2.4 GHz Wi-Fi**: at 143 s the wired card had sent 24 frames (all before the join), card 2 314; then the 5 GHz network |

**The scan defect (fixed in e4ccc6ad1, ours).**
- The radio scanned passively on every channel. A boot's first scan missed networks at 2.4 GHz, and `wifi` rescans
  only once, so two misses ended the join as REFUSED.
- aic8800 now probes, with the wildcard SSID, the channels the applied country lets it send on, as wpa_supplicant
  does on Linux. The others stay passive. A new host test covers it.
- The station-level rescan and a directed probe through wlanfm are asked of NET and APP:
  `ALL/2026-12-19T1938Z-MOB-request-a-join-must-not-fail-on-one-missed-scan.md`.

**(c) Reconnect after the access point goes away: not yet seen.**
- The maintainer was asked, through the coordinator, for three windows (19:08, 19:40–20:15, 20:30–21:30 UTC).
- No switch-off happened in them. The station held each link with no loss: 25 min, 40 min, and 68 min on the 5 GHz network
  (20:22–21:30 UTC, `wlan`'s minute counts 0 dropped).
- It waits for his reply.
- **The fourth attempt (22:05–23:00 UTC), at his «готов».**
  - A boot with e4ccc6ad1's image joined the 5 GHz network at 12.5 s from the board's file (DHCP at 23.6 s, ping
    5/5).
  - "Switch it off now" was signalled at 22:06:36 UTC and relayed at once.
  - Watched every 5 s until 23:00: no LINK DOWN, and frames every minute with 0 dropped (581 received in the last
    minute).
  - Linux's scan on the board right after (23:0x, the stored files compared on the board, no names printed) heard the
    5 GHz network from one access point only, `74:4d:28:52:2d:9e` at 5180 MHz, the one MIND was joined to. So no
    second AP with that name could have kept the link.
  - Its switch-off was not seen on the air. Whether he switched it, and which device, is asked.
  - p3 was restored from the copy (`1f78fdc4…`, the original region `2f58b4fc…`); GPT and EFI unchanged, `UOVNEXT.BIN`
    zero, Ubuntu's services active.
- **The router attempt (2026-12-20 06:02–12:00 UTC).** The maintainer chose to power off the whole router serving both
  networks.
  - A boot joined the 5 GHz network at 12.6 s and logged the gateway every 5 s for 6.5 h. Effector ran over Wi-Fi.
  - One outage was seen, 10:53:17–10:54:10 UTC (53 s): the gateway 192.168.2.1 stopped answering.
    - Effector's TCP session closed after 5 s with nothing acknowledged, and three TLS reconnects timed out.
    - Effector reconnected over Wi-Fi by itself 0.14 s after the gateway answered again.
  - **The Wi-Fi link never dropped.**
    - No LINK DOWN; the station stayed on the same access point.
    - Card 2 kept receiving frames (143 during the outage), and so did the wired card.
    - No rescan, no new DHCP, no fallback to the 2.4 GHz network.
    - So the access point and the LAN stayed up, and only the gateway went away. Whether that was his power-off is
      asked.
  - Four single-ping misses of under 5 s in the 6.5 h.
  - p3 restored and verified as before.
  - Recovery after the access point itself goes away: seen on 2026-12-20, below.

**(d) A start that joins by itself:** each of the three boots joined from the board's files at start, without LEG9.
A MIND-to-MIND restart was not made: a one-shot bench boot returns to Ubuntu.

## Recovery after the access point goes away, 2026-12-20

The maintainer powered off the router that serves both the 2.4 GHz and the 5 GHz network. Two one-shot boots of
e4ccc6ad1's image, joined to the 5 GHz network from the board's files. The board logged the gateway every 5 s and
`wlan`'s and netstack's own lines. Times in UTC, from the ring; this board, image and router only (MC-12.1).

**Run 1 (boot 15:27:05).** Off about 15:29:40; on about 15:39 (the maintainer's messages, through the coordinator).
- 15:29:43: the gateway silent over Wi-Fi.
- 15:29:50: the firmware ended the association (deauthenticated, reason 1). `wlan` logged LINK DOWN, LOST, retried the
  same AP after 3 s (refused), then scanned every 10 s.
- 15:29:52: netstack moved the default route to the wired card; it held card 2's address 30 s, then dropped it.
- 15:30:02: Effector reconnected by itself over the wired card.
- `wlan`'s automatic join tried 16 times in 8 minutes: every 10 s for 2 minutes, then once a minute. The network was
  absent from every scan.
- 15:38:24: the test script's own safety step ran `wifi leave` and joined again. The leave turned `wlan`'s automatic
  join off ("no automatic join until the next one"), so the rest of run 1 is the script's, not the station's.
  - The router was booting; its first join, at 15:48:24, associated but got no DHCP answer in 15 s.
  - The script joined again at 15:48:43; DHCP followed in 1 s.
- **The access point came back on channel 52 (5260 MHz), not 36**, with the same BSSID: the router chose a new
  channel at boot.

**Run 2 (boot 15:53:25), with a script that never leaves or joins after the first join.**
- 16:01:05: the gateway silent.
- 16:01:10: deauthenticated by the AP (reason 6); LINK DOWN, LOST. The route moved to the wired card at once.
- 16:01:45: `wlan`'s automatic join, third try, heard the network; associated in 0.45 s, handshake done.
- 16:01:55: DHCP on the same association, 10 s after link-up. Route back to card 2.
- Loss to address: 50 s.
- 16:02:21: a second loss, again reason 6 (the router was still settling).
  - 16:03:38: one association was refused. `wlan` set that AP aside for 10 minutes.
  - The setting aside only orders the choice, putting the network's other APs first (`dot11::scan::best_avoiding`). It
    did not hold back the only AP: the tenth try joined it at 16:04:33.
  - 16:04:54: DHCP on the same association, 20 s after link-up, then steady.
- Effector was on the wired card in this boot (its connection came before the Wi-Fi address) and never dropped.
- No fallback to the 2.4 GHz network: it was off too.

**What this shows and what it asks.**
- Detection within about 5 s.
- netstack's failover of the route and of new connections to the wired card at once.
- `wlan` rejoining by itself, and DHCP retried on the same association (smoltcp's DISCOVER every 10 s), without a new
  join.
- An existing connection that moved to the wired card stays there when Wi-Fi returns.
- Asked of NET:
  - the automatic join's backoff to once a minute after two minutes (`wlan/src/auto.rs`, FIRST_SPAN_MS, LATER_MS);
  - whether existing connections should return to the preferred card;
  - see `ALL/2026-12-20T1622Z-MOB-wlan-recovery-on-the-a733-backoff-set-aside-and-connections.md` on internal-dev-messages.
- The same day, a 53 s outage of the gateway alone (10:53 UTC) left the link up; Effector reconnected over Wi-Fi by
  itself.

## NET's three conditions on wlanfm 1.1, 2026-12-20, met 2026-12-23

NET accepted 1.1 for this radio on 2026-12-16 (`ALL/2026-12-16T1433Z-NET-wlanfm-1-1-reviewed-for-both-radios.md`) and
named what this branch still lacked in section 3 of `MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`.

1. **The interface's text.** `idl/wlanfm.wit` carries NET's 1.1 lines word for word, and `libmind/src/idl/wlanfm.rs` is
   generated from it.
2. **The group counter: a stated limit.** The firmware's MM_KEY_ADD_REQ takes no receive counter, so its group replay window
   starts at zero.
   - A group-addressed frame the access point sent before the join, with a counter below its current one, can be replayed
     once to the station.
   - `docs/profile/threat-model.md` says so. If a firmware version takes a counter, it is used and the limit goes.
3. **An association indicated while joined.** Every SM_CONNECT_IND is logged, past the trace's limit too.
   - Another BSSID: the keys are discarded, the firmware is told to disassociate, and the link ends in one `link-down` with
     cause `lost`. That holds during the key exchange as well, with no `link-up` before it.
   - The same BSSID: it is logged, and the link is kept.

**Found on the way, and fixed:**
- A group key was recorded by the first free place, so after enough rekeys at new firmware indexes one could be left in
  the firmware. A key now replaces the one with its own id, and the old one is taken out where its index differs.
- A key whose confirm is lost may be in the firmware at an index the driver does not know. The radio then refuses joins
  until it starts again.

**Host tests** (`aic8800/src/radio/tests.rs`), as NET's section 4 asks:
- each step lost in turn (message 1, message 2's confirm, message 3, message 4's confirm, each key's confirm, the port):
  one `link-down`, nothing kept;
- eight group rekeys, then one that fails;
- a leave, then a join to the same and to another BSS;
- another and the same BSS indicated while joined, and another during the exchange.

**Not seen on the board:** the changed driver has not run there, and this firmware has not been seen to roam.

## The A733 on `main`, 2026-12-30

The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board).

- The driver in `main` starts, scans and joins both bands. At 2.4 GHz it held the link for 17 minutes with 205 of 205 gateway pings over Wi-Fi and three group rekeys (image T).
- At 5 GHz the access point sat on channel 52, a radar channel, where the driver only listens for one dwell of about 115 ms a scan. It was heard in every other scan, held the join for 28 s and then left the air. Whether a second dwell on the listen-only channels would hear such a network each time was not tried.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
