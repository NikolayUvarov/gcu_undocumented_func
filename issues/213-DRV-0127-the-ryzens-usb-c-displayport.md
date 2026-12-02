# 213-DRV-0127 — `display`: a monitor on the Ryzen's USB-C (DisplayPort alternate mode) lit by MIND Core, also when plugged in after boot

**Type:** driver (`display`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-02; phase 1 on `claude/213-DRV-0127-usb-c-displayport`) · **Blocked by:** — for phase 1; phase 2's lighting by the maintainer's hands (a plug after boot) and, with three monitors, KRN's screen (below) · **Main task:** [213](213-amd-ryzen-pc.md) · **Roadmap:** the drivers track · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

`display` lights the Ryzen's two HDMI sockets itself ([213-DRV-0078](../issues-done/213-DRV-0078-a-display-driver-for-the-ryzens-radeon.done),
[0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done),
[0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done),
[0126](213-DRV-0126-hdmi-a-2-second-when-the-firmware-holds-hdmi-a-1.md)), follows both HDMI HPDs, and never touches the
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
- [ ] The AUX engine model: native read and write, I2C over AUX, DEFER retried, NACK, no reply, the HPD gone, the engine
  held by the DMCU refused; only the line's registers written; the engine as found after each.
- [ ] The EDID read over AUX from a sink model; the DPCD's capabilities and lane status parsed.
- [ ] Training against a sink model that asks for more swing and pre-emphasis: trained; one that never locks: refused
  at swing 3, at five tries, at a lost clock recovery; the patterns and DPCD writes in Display Core's order.
- [ ] The link's size for a mode within the sink's, the board's and the alternate mode's limits; a mode no link carries
  refused.
- [ ] The alternate mode read, awaited and the PHY taken and given back in Display Core's order.
- [ ] The DP plan: Display Core's order, only the chosen pipe's, DIG's and PHY's blocks, never the firmware's pipe; with
  `MIND_AMD_VBIOS` naming the Ryzen's image, its tables 12 (DP DTO) and 76 (DP enable, drive, disable) on PHY E run to
  their end on a model and write only PHY E's, DIG E's and the OTG's clock blocks.
- [ ] Every earlier case unchanged (the display host suites).

Phase 1, on the Ryzen (MC-12.1):
- [ ] With the USB-C monitor attached at power-on, the release reads the USB-C batch and the GOP's link's DPCD; both HDMI
  monitors lit as before.

Phase 2:
- [ ] A USB-C monitor plugged after boot lit and offered as a screen; dark and let go on unplug; lit again on replug.
- [ ] The maintainer's look.

## Progress

**2026-12-02:** the path read and the design written (above; hwdocs). The branch is `origin/main` with
`claude/213-DRV-0126-hdmi-a-2-second` and `claude/700-BLT-0015-hid-back-in-seconds` merged (the Ryzen runs both now).

## Related

[213](213-amd-ryzen-pc.md); [213-DRV-0126](213-DRV-0126-hdmi-a-2-second-when-the-firmware-holds-hdmi-a-1.md) (the
firmware's socket, the screen clear of the GOP's surface); [213-DRV-0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done)
and [0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done) (a second output beside the first);
[213-DRV-0095](../issues-done/213-DRV-0095-display-the-second-outputs-mode-from-its-edid.done) (the EDID over DDC);
[213-DRV-0096](../issues-done/213-DRV-0096-display-the-second-output-plugged-and-unplugged.done) (HPD followed);
KRN's [213-KRN-0285](213-KRN-0285-three-screens-a-client-of-the-compositor-per-driver-screen.md) (slots 7 and 8) and
[213-KRN-0271](../issues-done/213-KRN-0271-displays-grant-for-first-light.done) (the mailbox's page).
