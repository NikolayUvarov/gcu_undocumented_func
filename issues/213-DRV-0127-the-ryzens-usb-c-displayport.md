# 213-DRV-0127 — `display`: a monitor on the Ryzen's USB-C (DisplayPort alternate mode) lit by MIND Core, also when plugged in after boot

**Type:** driver (`display`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-09: phase 1 in `main` since round 201, its run with USB-C at power-on shown; left: phase 1's plug after boot on the Ryzen, then phase 2) · **Blocked by:** the Ryzen back on MIND Core (it has run Linux since 2026-12-03) and the maintainer's hands for a plug after boot; phase 2 also his word on training the firmware's link again after a replug and, with three monitors, KRN's screen (below) · **Main task:** [213](213-amd-ryzen-pc.md) · **Roadmap:** the drivers track · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

`display` lights the Ryzen's two HDMI sockets itself ([213-DRV-0078](../issues-done/213-DRV-0078-a-display-driver-for-the-ryzens-radeon.done),
[0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done),
[0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done),
[0126](../issues-done/213-DRV-0126-hdmi-a-2-second-when-the-firmware-holds-hdmi-a-1.done)), follows both HDMI HPDs, and never touches the
firmware's own pipe. A monitor on the USB-C socket (DisplayPort alternate mode; the maintainer's LG 2560x1600) works only
when it is attached at power-on: the firmware's GOP then drives it (DP-2, PHY E, OTG0) and MIND Core uses that frame
buffer. Plugged in after boot, nothing lights it: `display` has no DisplayPort path at all (no AUX channel, no DPCD, no
link training). The maintainer expects USB-C to work like the HDMI sockets (2026-12-02).

Logs of 2026-12-02 (`ryzen-typec-boot-ring.txt`: GOP 2560x1600 on USB-C, HDMI-A-1 second, HDMI-A-2 third;
`ryzen-0126-noUSBC-ring.txt`: GOP on HDMI-A-1, HDMI-A-2 third).

## The hardware path (phase 1, item 1)

Written out with its sources in [hwdocs/cezanne-display.md](../hwdocs/cezanne-display.md), section "The USB-C outputs"
(Linux v7.0's `amdgpu`, read, not copied). In short:
- **DP-2** (the maintainer's USB-C socket) is the VBIOS's path 4: PHY E (`UNIPHYE`, `RDPCSTX4`/`DPCSTX4`), DIG back end E
  (`DIG4_`, `DP4_`), AUX engine 3 (`DP_AUX3_`) on the DDC4 pads, HPD pin 4 (`HPD3_` block). **DP-1**, the other USB-C
  socket, is path 3: PHY D, AUX engine 2 on the DDC3 pads, HPD pin 3. Both have encoder caps 0x10F: HBR2 and HBR3 allowed
  by the board, a USB-C connector.
- **The alternate mode is the platform's.** Nothing in `amdgpu` for DCN 2.1 talks USB Power Delivery or sets a Type-C mux:
  the board's PD controller and the SoC's firmware enter the mode and switch the PHY's lanes, and the display driver reads
  the outcome in the PHY's `RDPCSTX_PHY_CNTL6` (`DPALT_DISABLE` 0: DisplayPort's lanes; `DPALT_DP4`: four lanes, else two),
  answers with `DPALT_DISABLE_ACK` when it takes and gives back the PHY, and waits up to 200 ms after a plug for the mode.
  The HPD pin follows the PD controller's DisplayPort HPD.
- **One SMU message**: Display Core on Renoir tells the SMU the largest DP symbol clock in use
  (`VBIOSSMC_MSG_SetPhyclkVoltageByFreq`, 0xA) through the display mailbox `display` already holds.
- **The stream**: the pixel clock from the OTG's DP DTO (VBIOS table 12 with `ATOM_DP_DTO`), the DIG front end and the DP
  block's MSA registers (no table 4), the back end in DP mode, the PHY by table 76 in DP mode at the link's symbol clock,
  link training over AUX (TPS1, then TPS2/3/4) with table 76's `SETUP_VSEMPH` for the drive, then the video unblanked
  (M/N, the steering FIFO, the stream enable).

## Design (phase 1, item 2)

The smallest path that lights a USB-C monitor as another screen, with hot-plug, beside every layout that works now.

1. **Outputs.** `light::DP_2` (PHY E, HPD 4, encoder 0x21, connector 0x13) and `DP_1` (PHY D, HPD 3, encoder 0x20), each
   with its AUX line (`aux::AUX3`, `AUX2`: engine, pads, HPD select, alternate-mode register).
2. **Read first, as for HDMI.** Step 1 gains a batch for the USB-C outputs, read only: both HPDs, both AUX engines'
   control, arbitration, status and receiver/transmitter set-up, the DDC3/DDC4 pads, DIG D/E's front and back ends and
   their DP blocks' link, training, stream and MSA registers, the OTGs' DP DTOs, and last each USB-C PHY's
   `RDPCSTX_PHY_CNTL6` (a PHY register: Display Core reads it on every USB-C detection; read last so a hang names it).
3. **The AUX channel** (`display/src/aux.rs`): native DPCD reads and writes and I2C over AUX, as Display Core does them
   on DCN 2.1 (the engine taken, the pads in AUX mode, the request, the reply and its codes, DEFER and timeout retries),
   only the line's engine and pad bits writable, and the engine given back as found after every transfer and failure (the
   way step 2 gives back the I2C engine).
4. **DisplayPort** (`display/src/dp.rs`): the DPCD's receiver capabilities and link status, the alternate mode read
   from `PHY_CNTL6` and the PHY's take/give-back handshake, the link's size for a mode, the EDID over I2C-over-AUX, and
   8b/10b link training against two narrow interfaces (the sink's DPCD; the source's pattern and drive), so that the
   training is one function both the host cases and the hardware run. The DP pipe's stages as a plan beside
   `dcn::first_light` (`dp::light_plan`): stages 1 to 5 as for HDMI with the DP DTO as the pixel clock, 6 the front end and
   MSA, 7 the back end in DP mode, 8 the PHY taken and enabled by table 76 in DP mode; the training and the unblank as
   steps the run carries out with the AUX line.
5. **Where it starts.** The firmware's pipe stays as it is in every layout:
   - *USB-C at power-on* (the GOP on DP-2): the USB-C socket is the firmware's own screen, as 0126 treats a firmware's
     HDMI socket. `display` reads its DPCD over AUX (the link the GOP trained: rate, lanes, lane status) and writes nothing
     of its pipe; both HDMI sockets as now. A plug or unplug there is named and nothing runs. *A DisplayPort sink loses
     its link when it is unplugged*: after a replug the firmware's screen stays dark until its link is trained again, which
     writes PHY E's DP registers (not its OTG, HUBP or OPP). That is a change of the "never touch the firmware's pipe"
     rule, so it is **asked of the maintainer, not done**.
   - *No USB-C at power-on* (the GOP on an HDMI socket): a USB-C monitor plugged later is followed by its HPD (every 50
     ms, settled 500 ms, as HPD 1 and 2); on a plug: the alternate mode awaited, the DPCD and EDID read over AUX, the mode
     (the EDID's preferred timing) and the link's size chosen; then the stages on the lowest free pipe, DIG front end of
     the output's own letter, the PHY taken, the link trained, the picture drawn and offered like an HDMI screen. On an
     unplug: the stream blanked, table 76 DISABLE, the PHY given back (`DPALT_DISABLE_ACK` 1), the stages undone, the
     screen let go.
6. **The screen.** Like an HDMI run: the second screen (slot 5) unless the GOP's surface reaches into it, else the third
   (slots 7 and 8). With the maintainer's three monitors and no USB-C at power-on, the GOP is HDMI-A-1's 3440x1440 (slot
   5 blocked) and HDMI-A-2 has the third screen, so **the USB-C monitor has no screen until KRN gives one** (request
   below). With HDMI-A-2 empty, the third screen is free and the USB-C monitor can take it now.
7. **Phases.** Phase 1 (this branch): items 1 to 4 of the brief: the path, this design, the AUX channel, DPCD, EDID,
   alternate mode, training and the DP plan on models; on the Ryzen the read-only batch and the DPCD of the firmware's
   USB-C link; the follower naming USB-C plugs and reading the plugged monitor's DPCD and EDID (a build switch `USB_C`,
   `Dpcd` in a release). Phase 2: the lighting (`USB_C` `Light`), after the maintainer's plug after boot has shown the
   alternate mode, AUX and EDID on the hardware.

## Asked of KRN (not done here)

- **A screen for a fourth monitor**, or slot 5 past the GOP's actual frame buffer (0126's request): with the GOP on
  HDMI-A-1 at 3440x1440 (pitch 3456, 0x12FC000 bytes of BAR 0) and HDMI-A-2 on the third screen, a USB-C monitor plugged
  later has none. Either init grants display slot 5 from the GOP's stride and height (BAR 0 [0x1300000, 0x2700000) would
  overlap slot 7, so slot 7 moves too), or a fourth screen: BAR 0 [0x3800000, 0x4C00000) as display's pixels in a new slot
  and a third client of the compositor badged for it (`display.wit`'s badges name second and third screens only).
- **One SMU message through the mailbox display already holds** (213-KRN-0271's page): `VBIOSSMC_MSG_SetPhyclkVoltageByFreq`
  (0xA, argument the DP symbol clock in MHz), as Display Core sends it on Renoir before a link at a new rate. No new grant;
  KRN's word that display may send it. Phase 2 needs it only for a link faster than the PHY clocks already in use.

## Plan

1. The path and this design (done above; hwdocs).
2. `dcn.rs`: the registers and fields (AUX engines, the DP blocks, DDC3/DDC4 pads, the DP DTOs, `RDPCSTX_PHY_CNTL6`).
3. `aux.rs` and `dp.rs` with their host cases (`tests/display_aux_host.rs`, `tests/display_dp_host.rs`): each new check
   seen to fail without its code.
4. Step 1's USB-C batch; at start, the firmware's USB-C link's DPCD read over AUX (read only for the pipe); the follower
   naming USB-C plugs and, on a plug after boot, reading the alternate mode, DPCD and EDID (`USB_C` `Dpcd`).
5. On the Ryzen: one release with the USB-C monitor attached at power-on (the read-only batch and the GOP's link in the
   log; every HDMI screen as before).
6. Phase 2 (after the maintainer's plug after boot and KRN's answers): the lighting.

## Acceptance criteria

Phase 1, on models (host cases, not proofs: MC-12.2):
- [x] The AUX engine model: native read and write, I2C over AUX, DEFER retried, NACK, no reply, the HPD gone, the engine
  held by the DMCU refused; only the line's registers written; the engine as found after each.
- [x] The EDID read over AUX from a sink model; the DPCD's capabilities and lane status parsed.
- [x] Training against a sink model that asks for more swing and pre-emphasis: trained; one that never locks: refused
  at swing 3, at five tries, at a lost clock recovery; the patterns and DPCD writes in Display Core's order.
- [x] The link's size for a mode within the sink's, the board's and the alternate mode's limits; a mode no link carries
  refused.
- [x] The alternate mode read, awaited and the PHY taken and given back in Display Core's order.
- [x] The DP plan: Display Core's order, only the chosen pipe's, DIG's and PHY's blocks, never the firmware's pipe; with
  `MIND_AMD_VBIOS` naming the Ryzen's image, its tables 12 (DP DTO) and 76 (DP enable, drive, disable) on PHY E run to
  their end on a model and write only PHY E's, DIG E's and the OTG's clock blocks (and table 12's known write of PHY A's
  `FUSE0`, which the guard of 0126 handles).
- [x] Every earlier case unchanged (the display host suites).

Phase 1, on the Ryzen (MC-12.1):
- [x] With the USB-C monitor attached at power-on, the release reads the USB-C batch and the GOP's link's DPCD; both HDMI
  monitors lit as before. Release 202612021324, above.
- [ ] A USB-C monitor plugged in after boot: the alternate mode, its DPCD and EDID read over AUX (the maintainer's hands).

Phase 2:
- [ ] A USB-C monitor plugged after boot lit and offered as a screen; dark and let go on unplug; lit again on replug.
- [ ] The maintainer's look.

## Progress

**2026-12-02:** the path read and the design written (above; hwdocs). The branch is `origin/main` (7bc525030, round
200: ABI 44, handoff 46) with `claude/213-DRV-0126-hdmi-a-2-second` and `claude/700-BLT-0015-hid-back-in-seconds` merged
(the Ryzen runs both now).

**The code** (plan items 2 to 4; branch `claude/213-DRV-0127-usb-c-displayport`):
- `dcn.rs`: the AUX engines, the DP blocks, the DDC3/DDC4 pads, the DP DTOs and `RDPCSTX_PHY_CNTL6`, with their fields.
- `aux.rs`: AUX transfers in Display Core's order; native DPCD reads and writes, the EDID over I2C-over-AUX; DEFER,
  timeouts and invalid replies tried again; only the line's engine and pads written (`light::writable_at`); the engine
  given back as step 1 found it.
- `dp.rs`: DP-2 and DP-1; the DPCD's capabilities and link status; the alternate mode and the PHY's take and give-back;
  the link's size; 8b/10b training against two narrow interfaces; the DP pipe's plan, its off plan, the pattern and the
  drive (table 76's `SETUP_VSEMPH`).
- `batches.rs`: step 1's batch 15, read only (the DIG, DP block and PHY register of a line only with a sink on it, the PHY
  register last).
- `usbc.rs`, `start.rs`: at start, each USB-C sink's DPCD and EDID read over AUX: the firmware's screen's link shown,
  nothing of its pipe written; a sink no one drives gets its link chosen, not lit. After it, both USB-C HPDs followed; a
  plug awaited in the alternate mode (200 ms) and read the same way; the firmware's screen's plug and unplug named, its
  link's status read, nothing run. The build switch `USB_C` (`Dpcd` in a release).

**On the model** (host cases, not proofs: MC-12.2), each new check seen to fail with its code taken out:
- `tests/display_aux_host.rs`, 19 cases: the AUX engine and a sink: reads, writes, the EDID, DEFER, NACK, silence, invalid
  replies, the HPD gone, the DMCU holding the engine, a refused grant, the engine enabled and its pads in AUX mode, only
  the line's registers written, the engine as found after every session; batch 15; the start's read of the firmware's
  screen and of a sink no one drives; a plug after boot settled, awaited in the alternate mode and read; the firmware's
  screen's replug; a plug that never enters the mode.
- `tests/display_dp_host.rs`, 14 cases: capabilities, status, the alternate mode, the link's size, training (the drive
  raised as asked, TPS4/TPS3/TPS2, failures at swing 3, at five tries, at a lost clock recovery, at five equalization
  tries, a failed write), the plans' order and blocks, the off plan; the Ryzen's tables 12 and 76 in DP mode on PHY E
  (`MIND_AMD_VBIOS`): they end and write only DP-2's path and OTG 2's DTO, but for PHY A's `FUSE0` (hwdocs).
- The display suites: light 107, batches 19, ddc 10, hpd 9, display 16, atom 11, picture 6, screen 4, taps 5: all passed,
  the HDMI layouts unchanged.

**Found on the way** (hwdocs): table 12 with `ATOM_DP_DTO` writes the DTO's phase and enable, never its modulo; batch 15
reads the modulos the firmware left.

**Release 202612021324 on the Ryzen** (the server's `update_agent`, slot A confirmed; `init`'s `BUILD: BRANCH
claude/213-DRV-0127-usb-c-displayport, COMMIT 3e763f9fefb7`; the USB-C monitor on at power-on, so `USING GOP 0: 2560x1600`):
- Batch 15 read 55 registers, nothing written: DP-2's HPD 4 senses; AUX3 on, watching HPD 4, held by nobody; the DDC4 pads
  in AUX mode with `DDC_PAD4_I2CMODE` 1; DIG E in DP mode from OTG 0, trained, four lanes, the stream on; PHY E in the
  alternate mode with four lanes (`RDPCSTX4_RDPCSTX_PHY_CNTL6` 00194444); every OTG's DTO modulo 598.875 MHz. DP-1 has no
  sink: its DIG, DP block and PHY were not read. The PHY register's read did not hang the machine.
- `DP-2: THE FIRMWARE'S OWN SCREEN (PHY E DRIVES IT): LEFT AS IT IS; ITS LINK READ OVER AUX3, NOTHING OF ITS PIPE WRITTEN`;
  `AUX3: 24 REQUESTS, 0 DEFERS, 0 RETRIES IN 13791 US; 2 WRITES PUT BACK, 4 OF 4 REGISTERS AS BATCH 15 READ THEM`;
  `DPCD 1.2: AT MOST HBR2 x 4 LANES; ENHANCED FRAMING 1, TPS3 1, TPS4 0, DOWN-SPREAD 1`;
  `THE LINK AS SET: HBR x 4 LANES (0x100 0A, 0x101 84); LANES 0-3 7777 (1 CR, 2 EQ, 4 LOCKED), ALIGNED 1; SINK COUNT 1`;
  the EDID read over I2C-over-AUX, two blocks, its preferred timing 2560x1600 at 59.972 Hz, 268.5 MHz. The GOP's link is
  the one `dp::choose` picks for that mode.
- HDMI-A-1 lit as the second screen (3440x1440) and HDMI-A-2 as the third (1366x768), as before; both USB-C HPDs followed
  (`DP-2: HPD 4 FOLLOWED ... THE FIRMWARE'S OWN SCREEN`, `DP-1: HPD 3 FOLLOWED ... SENSE 0`); no failure in the log.

**Bench release 202612021426** (slot B confirmed): this branch at 9f6cfefa6 with DRV's 213-DRV-0129, 0130 and 0131 merged
in a bench tree only, at the coordinator's word, for their board run (`BUILD: BRANCH HEAD, COMMIT 861a7cf73578`): `display`'s
lines as in 202612021324 (the GOP's link read over AUX3 again, 24 requests, the engine as found), both HDMI screens up.
That boot (142) ended at 15:25 UTC, 55 minutes in.

*Corrected on 2026-12-03.* This note first read that end as a reset with no log of MIND Core's last minutes left. That
was wrong: the boot's own log, `log:/boot0142.log`, survived on the stick, and it ends with a clean shutdown by the
machine's power button, not a reset or a crash:

```
[ 3310.502] init(1) [INIT] THE POWER BUTTON WAS PRESSED: SHUTTING DOWN
[ 3310.502] init(1) [INIT] TURNING OFF THE MACHINE: THE VOLUMES WRITTEN, THE SERVICES STOPPED
[ 3310.689] init(1) [INIT] effector ENDED WITHIN THE NOTICE
```

- `init` acts on the chipset's latched `PWRBTN_STS` alone, which no software sets.
- The site's network had been down from about 15:00 to 15:25 UTC on every MIND machine there. The press came 12 s after
  the Ryzen reached the server again, and the machine was then started in Linux for another project's work.
- The investigation is [213-DRV-0132](213-DRV-0132-the-bench-boots-end-at-1525-was-the-power-button.md) (open). It reads each of the
  three merged fixes and `display` for what could stop the machine, and finds none.
- What would name such an end at the next boot, the AMD FCH's record of the last reset, is asked of `KRN`:
  `KRN/2026-12-02T2113Z-DRV-the-amd-fchs-record-of-the-last-reset-read-at-boot.md` on `internal-dev-messages`.

At 18:03 UTC the machine was put back to MIND Core on the same slot (Linux's `boot_switch.py once`): boot 143, the same
build. It showed the same lines again, with both HDMI screens up. It ran 3 h 5 min, to 21:08 UTC when its whole log was
read, and no service ended or restarted.

The maintainer saw the picture on the USB-C monitor with this branch's build (the monitor attached at power-on, the
firmware's own screen).

**What phase 1 leaves for the maintainer's hands** (not done; the build on the Ryzen now does the reading): a USB-C
monitor plugged in after boot is followed and read on the host model only. On the machine it needs the USB-C monitor
taken out before a restart (the GOP then on HDMI-A-1, also 0126's open case), plugged in after MIND Core is up, taken
out and plugged in again; the log then shows the alternate mode's arrival, the sink's DPCD and EDID over AUX and the link
`display` would choose. The firmware's own USB-C screen taken out and put back shows its link's status after a replug
(the question of training it again, above).

**2026-12-03, with `main` 9324d1878 merged** (LEG9, `MIND_SSHD`, 4 CPUs): `scripts/ci_local.sh` passed these groups:
- "build (x86)";
- "host tests" (7241 passed, 0 failed);
- "build (x86 test programs)";
- "x86: boot, display, shell, memory, clock".

Two groups failed once and then passed when run again alone, as the gate runs a failed group:
- **"x86: services, storage, audio"** failed in `sound_kept_check`. One second after `MIND>` the shell had not yet logged
  `THE LEVELS FROM data/sound.conf`. That check has failed once and passed before (DRV's landing request for 000-DRV-0073,
  2026-11-20).
- **"x86: keys, shell, tools"** failed in `console_check`. `ps` caught `init` in `CALL`, not `RECV`.

Neither `display` nor `bt_hci` runs in QEMU (`NOT STARTED: NO DEVICE` in those suites' logs). The same two groups passed
on 213-DRV-0131's branch, on the same `main`, between the failure and the rerun.

**2026-12-09: phase 1 is in `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit da970f61a), with
213-DRV-0126, which it builds on, and the gate of that round green.
- **Shown:** every phase 1 criterion on the models, and the run with the USB-C monitor attached at power-on
  (release 202612021324, then the bench boots 142 and 143).
- **Not shown:** a USB-C monitor plugged in after boot, on the Ryzen. No MIND build has run there since 2026-12-03
  17:17 UTC: the machine runs Linux for the maintainer's other project, and its MIND agent is offline. The run needs
  the machine back on MIND Core with a build from `main`, then the maintainer's hands: the USB-C monitor out before a
  restart, plugged in once MIND Core is up, taken out and plugged in again. That boot with no USB-C monitor also shows
  213-DRV-0126's case with `main`'s `display`.
- **Phase 2 waits for that run and for two answers from the maintainer:**
  - whether `display` may train the firmware's DP link again after a replug, which writes PHY E's DP registers (this
    issue recommends yes);
  - whether to ask `KRN` for a fourth screen, or for slot 5 past the GOP's actual frame buffer. The request above is
    written here and has not been sent to `KRN`.

## Related

[213](213-amd-ryzen-pc.md); [213-DRV-0126](../issues-done/213-DRV-0126-hdmi-a-2-second-when-the-firmware-holds-hdmi-a-1.done) (the
firmware's socket, the screen clear of the GOP's surface); [213-DRV-0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done)
and [0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done) (a second output beside the first);
[213-DRV-0095](../issues-done/213-DRV-0095-display-the-second-outputs-mode-from-its-edid.done) (the EDID over DDC);
[213-DRV-0096](../issues-done/213-DRV-0096-display-the-second-output-plugged-and-unplugged.done) (HPD followed);
KRN's [213-KRN-0285](213-KRN-0285-three-screens-a-client-of-the-compositor-per-driver-screen.md) (slots 7 and 8) and
[213-KRN-0271](../issues-done/213-KRN-0271-displays-grant-for-first-light.done) (the mailbox's page).
