# 205-DRV-0141 — the A733's AIC8800-family Wi-Fi over SDIO

**Type:** driver (a new Wi-Fi driver) · **Owner:** `DRV`, delegated to MOB for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09; Codex's session until 2026-12-14, the Claude session since 2026-12-16); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** in progress (2026-12-16: firmware running and a passive scan per band on the board, bench boots of 1216b; the wlanfm 1.1 radio host-tested on `claude/205-DRV-0141-aic8800-wlanfm`) · **Blocked by:** KRN's wiring: `init` gives `aic8800` a wlanfm endpoint and `wlan` its client on the A733 (request `KRN/2026-12-16T1404Z-MOB-request-init-gives-wlan-aic8800-as-its-fullmac-radio.md` on internal-dev-messages); NET's review of wlanfm 1.1 for both radios (`ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md`), the join only · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** D, H · **Constitution:** MC-1.5, MC-5.1, MC-11.9, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 1 (2026-12-11). Vendor SDIO IDs c8a1:0082 and c8a1:0182 sit on the SDIO host at 0x04021000, SPI 162. That host is separate from the microSD controller of 205-MOB-0025.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the SDIO transport and the exact chip and firmware protocol.
- Deliver the firmware as AGENTS.md says for proprietary files: fetched into `proprietary/`, checked by SHA-256, copied onto the disk, never committed. Record its source and licence.
- The station side is NET's `wlan`, over `wlanfm.wit` if the chip is FullMAC (as `bcm_fmac`) or `wlanhw` if not. Country policy with NET: Uzbekistan, from the owner's verified catalogue.

## Acceptance criteria

- [ ] On the board (MC-12.1): a scan; a join to the maintainer's network with the PMK kept as `wlan` keeps it; DHCP; and recovery after the access point goes away.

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

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
