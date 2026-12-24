# 205-DRV-0142 — the A733's native display: DE, TCON and HDMI owned by MIND

**Type:** driver (`sunxi_display` or a new display driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2, after USB and Ethernet · **Status:** in progress (2026-12-12: 3440x1440 boot mode confirmed by the maintainer, native mode setting and hotplug pending) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md); [177](177-display-output.md) · **Roadmap:** G, H · **Constitution:** MC-1.5, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 radio and native display ownership", point 2 (2026-12-11). The original firmware left one 1920x1080 GOP scanout. The new boot path selects 3440x1440 on the tested monitor. Once started, `wm` still cannot change modes, follow hot-plug, read EDID or flip without tearing.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish the DE, TCON and HDMI PHY ownership, the clocks and bounded frame memory.
- Serve the existing display interface (`display.wit`, with its flip calls of 1.6), so `wm` and the aquarium are unchanged. Reuse `sunxi_display` where the A733's blocks match the H616's (100004-DRV-0122), and say where they do not.
- Keep the console if anything fails: fall back to the firmware's scanout.

## Acceptance criteria

- [ ] On the board (MC-12.1): EDID read, a mode chosen, the picture seen by the maintainer, hot-plug followed, and flips without tearing at vblank.
- [ ] The attached monitor's preferred timing is selected when supported, with its actual timing and dimensions logged; the console and wm keep correct proportions. Unsupported or invalid EDID falls back explicitly, without advertising a mode the scanout cannot drive.
- [ ] On failure the console stays.

## Maintainer report and source check — 2026-12-12

During the SD candidate's native boot the maintainer reported that the
screen resolution does not match the monitor. The keyboard works through
an additional USB hub. The current monitor's EDID and active timing have
not been captured on this boot; do not infer them from an earlier monitor.

The pinned experimental firmware `408c9cb091d0aa991b78a20cc8162b4ace385a4d`
explains the current limitation: `SunxiHdmiDxe.c` programs fixed CEA
1920x1080p60 timing, with `FB_W=1920` and `FB_H=1080`.
`SunxiSimpleFbGopDxe.c` exposes `MaxMode=1`, accepts only mode 0, and refuses
other modes. The previous native baseline log likewise reports
`GOP 0: NO EDID` and one 1920x1080 mode. The same firmware binary is used
for this trial. This is not a wm scaling setting that can add a new mode.

Sources at that pin:
- [HDMI programming](https://github.com/by-ai-for-ai/edk2-a733/blob/408c9cb091d0aa991b78a20cc8162b4ace385a4d/Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiHdmiDxe/SunxiHdmiDxe.c).
- [GOP mode enumeration](https://github.com/by-ai-for-ai/edk2-a733/blob/408c9cb091d0aa991b78a20cc8162b4ace385a4d/Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiSimpleFbGopDxe/SunxiSimpleFbGopDxe.c).

Next: capture the current EDID/timing under Ubuntu after the current MIND
log has been collected, qualify DDC and the matching clock/PHY/TCON/DE
programming, and keep the known scanout as a bounded fallback. Changing
only framebuffer dimensions would not change HDMI timing and is not a
valid fix. No additional firmware write or reboot was made for this report.

## Implementation progress — 2026-12-12

The current Ubuntu boot and EDID were captured after the native log was
recovered. The attached KQ34C144C monitor's preferred dimensions are
3440x1440. DRM timing is 324 MHz / 60 Hz nominal, but its actual PHY PLL
register is `e807b602`, 297.375 MHz / about 55.07 Hz. The distinction is
recorded instead of carrying the nominal rate into a hardware claim.

`tools/a733_firmware/display.py` and `display_mode.h` add bounded DDC,
strict matching of that captured DTD, the corresponding timing/PHY/DE
profile, 32 MiB reserved framebuffer and consistent GOP geometry/EDID.
A different or invalid EDID keeps the original 1080p fallback. This is a
boot-mode correction; the native display interface, hot-plug and vblank
flip acceptance criteria remain open. The firmware build succeeds; host
fault models and a one-shot board run follow on this exact candidate.
Evidence: `/mnt/d/OrangePi4/mind-port-20261209/native-network-display-20261212/`.

### First native candidate — 2026-12-11 22:48 UTC

Firmware `6d0ebd4cff2790599152fe370aaa301636ef591dd8d8fbb3edb608f1ca48dbfb`
booted MIND and retained Effector485. The actual native log reported
1920x1080 and no EDID, so the fallback worked but the desired mode did not.
The DDC code masked its master's completion/error status before polling
that same source. It now leaves that status enabled and masks only its
CPU interrupt through IH_MUTE_I2CM_STAT0. The fault model also models
these masks; this next candidate still needs its own native observation.

### Native preferred-mode result — 2026-12-11 22:56 UTC

Firmware `856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7`
from bec87b908 (fast-test dd24bf343 before its 14 host checks) reads the
monitor's 256-byte EDID. Native receipt e485-6b1c7fd5-12261 records both GOP
outputs as 3440x1440, stride 3440, BGR at fc000000, and the loader choosing
the monitor's preferred mode. The compositor reports the same dimensions;
`screen modes` independently reports 3440x1440 in use. Effector485 remains
responsive and wm was started from the shell (PID 42). The maintainer confirmed the normal, full-screen, unstretched image on
2026-12-12. This establishes the boot selection on this
monitor, not general mode support, hot-plug or vblank flipping.

## The self-view and a first DE step, 2026-12-16

- **The loop.** The board's HDMI goes into the MacroSilicon 534d:2109 capture stick on its own USB (Ubuntu's EDID
  name "HDMI TO USB"). So MIND can look at its own screen without a person.
- **The black capture** of the 2026-12-16 window was the camera showing its own screen full-screen (205-DRV-0157). It
  is not evidence against HDMI output.
- **The firmware.** The UEFI firmware that starts MIND is NVMe p1's `/boot/mind.img`, SHA-256
  `856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7`: bec87b908, which keeps the DE layer and blender
  after ExitBootServices. The SPI flash holds the vendor boot (spi0.0, 16 MiB, SHA-256
  `0943d69a0bf4b2eea5ff1a05b04dd41953c11adb84ebf20b32f9d801a0451ce3`), not our UEFI. No SPI write is involved.
  Both were read read-only from Ubuntu on 2026-12-16.
- **With the capture stick's EDID,** the firmware takes its 1080p path: MIND's log says GOP 0 1920x1080 at 0xFC000000.
  That path has not had a picture confirmed on this board.
- **The first native step** (`claude/205-MOB-0023-a733-bench-1216b` 6b05aabe2):
  - init reads VCH0 layer 0 (attributes, size, pitch, address), the blender and DE top's status once at boot, and logs
    them;
  - it puts the layer and blender back on only when they are off and the layer scans the boot screen;
  - register facts are from the pinned firmware's SunxiHdmiDxe (edk2-a733 408c9cb0);
  - host test `tests/a733_display_host.rs`.
- **Plan for native mode setting.** The register sequences for both boot modes are in `tools/a733_firmware`
  (`display_mode.h`, the wide profile, and SunxiHdmiDxe's 1080p values):
  1. a `sunxi_display` back end for the A733 replays the DE/TCON_TV/HDMI sequence for a mode chosen from the EDID the
     firmware publishes;
  2. it polls HPD at the DW-HDMI;
  3. each step is checked through the self-view, so no one needs to watch.

  A mode change and a replug still need the maintainer's monitor, batched.

## The bench boot of 1216b, 2026-12-16: MIND's picture reaches HDMI

One MIND boot, 2026-12-16 11:51–12:02 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`, code 6b05aabe2. ISO before seeding `52c977ab…f9b6`, seeded privately with the
owner ID, the firmware and `autorun-display.msh` (`949f66a1…b42b`). Not on trial, returned over effector485. Logs and
files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b/`. Evidence for this board, this image and this
boot only (MC-12.1).

- **The DE at boot.** `[INIT] A733 DE: LAYER 0xFF008405 SIZE 0x437077F PITCH 7680 AT 0xFC000000, BLENDER 0x101, TOP
  0x7D0011; BOOT SCREEN 0xFC000000` (0.285 s), then `THE BOOT SCREEN IS SCANNED`. Nothing was written.
- **The self-view.**
  - With the shell's screen in front, a camera still taken in the background (`run camera -s … &`, typed at the
    shell over the cable) is 88.8% non-black, mean lit colour #151625. It shows the shell's text.
  - MIND's own screenshot at 25 s is 1920x1080, 99.3% non-black, mean #212331.
  - Judged with `judge-bmp.py`. PNGs in `~/.local/share/mind-bench/a733-wifi-trial/selfview-1216b/`.
- **The loop.** The autorun's stills were black: the camera was in front, a feedback loop. wm started in the
  background did not come in front of the shell.
- **This establishes** HDMI output of the boot screen at 1920x1080 into this capture device, with the firmware
  856589050d26. It does not establish mode setting, hotplug or another monitor.

## The second bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 12:37:47–12:55:46 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench
branch `claude/205-MOB-0023-a733-bench-1216b`, code c8c65ac1a. ISO before seeding `635c2b77…3f24`, seeded privately
with the owner ID, the firmware and `autorun-bg.msh` (`72a5821c…a913`). Not on trial, returned over effector485; the
original region was written back and verified at 12:57. Logs and files are private, on LEG9 in
`~/mind-wt/a733-notes/bench1216b2/`. Evidence for this board, this image and this boot only (MC-12.1).

- **The DE at boot.** `A733 DE: LAYER 0xFF008405 SIZE 0x437077F PITCH 7680 AT 0xFC000000, BLENDER 0x101, TOP
  0xCC0111; BOOT SCREEN 0xFC000000`, then `THE BOOT SCREEN IS SCANNED` (0.285 s). Nothing was written.
- **MIND's own screenshot** at 25 s: 1920x1080, 99.3% non-black, mean lit colour #222431. It shows the shell's screen.
- **No HDMI self-view this boot.** A second camera (0BDA:3035) was on the board, and it came up as camera 0. The
  autorun's `camera` took that one, not the 534D:2109 capture stick. So nothing new about HDMI output is shown here.
  Round 1's self-view stands.
- **Next:** name the capture stick in the autorun (`camera 1`, or by its USB IDs).

## The third bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 13:22–13:30 UTC (the reboot into it at 13:22:02; the cable answered at 13:22:37), under
the coordinator's conditions of that day, after the NPU agent's fourth boot. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build, with `aic8800` rebuilt at b5b1b4377
(`d9ac4b67…`) and the manifest signed again. ISO before seeding `4ac347b5…09ae`, seeded privately with the owner ID,
the firmware and `autorun-selfview.msh` (`1f76d7e0…9342`). Not on trial, returned over effector485. The original
region was written back and verified at 13:31. Logs and files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b3/`.
Evidence for this board, this image and this boot only (MC-12.1).

- **The DE at boot:** `TOP 0x3D0011`, then `THE BOOT SCREEN IS SCANNED`. Nothing was written.
- **The HDMI self-view through the capture stick 534D:2109**, named in the autorun as camera 1. video_gw listed `0 "USB
  2.0 RDSC Camera", 1 "USB Video"`, and the capture opened `CAMERA 1 "USB Video"`.
  - The 10 s clip's frames show the shell's screen: text lines and the camera mark at the top right.
  - The still is 1.0% non-black. It is the stream's first frame, darker than the clip's.
- **This establishes** the boot screen's 1920x1080 reaching HDMI on this board again, as in the first bench boot. It
  does not establish mode setting, hotplug or another monitor.

## MIND sets the mode itself: 1280x720 on the A733, 2026-12-16

One MIND boot, 2026-12-16 14:18–14:20 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` rebuilt at
542180b98 and `aic8800` at 781b69c45, the manifest signed again; packaged at 5b6c7bb8d with the link words
`npu-identity` and `a733-720p`. ISO before seeding `52f2ff08…2ccd`, seeded privately with the owner ID, the firmware
and `autorun-selfview.msh`. Not on trial, returned over effector485. The original region was written back and verified
at 14:21. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b4/`. Evidence for this board, this image and this
boot only (MC-12.1).

**The code** (542180b98):
- `sunxi_display/src/a733.rs` holds, for one CEA timing, the steps that re-time the running output, in the order of the
  firmware's `SunxiHdmiDxe`:
  1. TCON TV stopped; the DesignWare frame composer's timing and VIC;
  2. the top PHY's PLL, with its gate and lock check off around the new factors, locked, gated on;
  3. the Synopsys PHY's MPLL and drive over its I2C master, TMDS-locked;
  4. TCON TV's timing, fill window and start delay;
  5. the DE's five sizes and its commit.
- The rows are facts of the vendor's GPL tree (phy_top.c, phy_snps.c, tcon_tv_reg.c), read and not copied; recorded in
  THIRD_PARTY.
- A failed step puts the firmware's 1080p60 back by the same steps.
- init binds the HDMI node and TCON TV 0 by their exact tuples and lends them with the DE. With the link word
  `a733-720p` the driver re-times; without it, it only reads.
- Host test `a733_hdmi` (5): for 1080p60 the steps give back the firmware's own values; 720p60 carries CEA-861's
  numbers and the vendor's rows; the order is checked.

**The board, this boot:**
- `A733 HDMI AS THE FIRMWARE LEFT IT: TCON TV (1920, 1080, 2200, 1125), TOP PHY PLL 0xe80f5a00, PHY_STAT0 0xf3, DE
  OUTPUT 0x0437077f` (5.450 s).
- `RE-TIMED TO 1280x720 AT 74250 KHZ (VIC 4) IN 82 MS` (5.580 s). No step failed.
- `NOW: TCON TV (1280, 720, 1650, 750), TOP PHY PLL 0xe81f5a00, PHY_STAT0 0xf3, DE OUTPUT 0x02cf04ff`. PHY_STAT0 0xf3
  is TMDS lock, hot-plug and receiver sense on all four lines.
- **The self-view** through the capture stick 534D:2109 (camera 1, 640x480 YUY2) about 26 s later. The clip's frames
  show the shell's screen, steady from the first to the last frame. Against the 1080p self-view the text is about 1.5
  times larger, lines run past the right edge, and the camera mark at the 1920-wide screen's top right is gone: the boot
  screen's top-left 1280x720.
- Frames (private): `~/.local/share/mind-bench/a733-wifi-trial/selfview-1216b4/`.

**This establishes** that MIND re-times this board's HDMI output from the firmware's 1080p60 to CEA 720p60 into this
capture device. It does not establish:
- the maintainer's monitor;
- any other mode;
- EDID or hot-plug;
- scaling the screen to the mode (the compositor still draws 1920x1080);
- the next step: the DE's scaler or a 1280x720 screen for the compositor, then EDID and the mode it prefers.

## The mode from the EDID, and 720p filling the screen, 2026-12-16

One MIND boot, 2026-12-16 14:40–14:43 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` at
4c81e932a and `aic8800` at 781b69c45, signed again, packaged with `npu-identity` and `a733-720p`. ISO before seeding
`8e033b48…544e`, seeded privately with the owner ID, the firmware and `autorun-display2.msh`. Not on trial, returned
over effector485, restored and verified. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b5/`. Evidence
for this board, this image and this boot only (MC-12.1).

**The code** (4c81e932a):
- `sunxi_display` reads the sink's EDID over the DesignWare DDC master, as the firmware's `MindDdcRead` does, and says
  its name and preferred timing.
- It sets that mode where it has rows (1080p60 and 720p60, within 0.5%), else 1080p60.
- A smaller mode fills the screen:
  - the layer keeps the 1920x1080 boot screen;
  - VCH0's scaler (the DE352's ASU, at DE+0x104000) scales it;
  - the blender and DE top take the mode.
- The taps are a tent as wide as the ratio, computed here. The vendor's sources give only the place, the words and the
  tables' format (THIRD_PARTY).
- The same size turns the scaler off.
- Host test `a733_hdmi` (8): the taps, the scaler's words, the order, and the 1080p fallback.

**The board:**
- `A733 EDID (256 BYTES) OF "HDMI TO USB": PREFERRED 1920x1080 AT 148500 KHZ (TOTAL 2200x1125); SET AS IT IS`, then
  `1920x1080 RUNS ALREADY: NOTHING WRITTEN` (5.71 s).
- At 45.7 s: `RE-TIMED TO 1280x720 AT 74250 KHZ (VIC 4) IN 52 MS; THE 1920x1080 BOOT SCREEN SCALED TO IT BY VCH0'S
  ASU`. Read back: TCON TV 1280x720 with totals 1650x750, PLL 0xe81f5a00, PHY_STAT0 0xf3, ASU 0x111 with its output
  720p, the layer 1920x1080.
- **The self-view** (camera 1, the stick):
  - Before the switch (the EDID's 1080p) and after it (720p), the clips' frames show the whole shell screen, the camera
    mark at its top right included.
  - At 720p the whole 1920x1080 screen is shown scaled, not cropped, with no artefacts seen at 320x240.
  - Frames (private): `~/.local/share/mind-bench/a733-wifi-trial/selfview-1216b5/`.

**Not established:**
- a screen laid out at 1280x720 (the compositor and tasks still draw 1920x1080). That needs `BootInfo` at that size from
  boot; asked of KRN in `KRN/2026-12-16T1445Z-MOB-request-a733-display-in-init-and-a-720p-boot-screen.md`;
- modes beyond the two with rows;
- hot-plug;
- the maintainer's monitor (3440x1440: no rows, so it would fall back to 1080p).

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.

The maintainer confirmed on 2026-12-12 that the 3440x1440 HDMI image is normal, fills the monitor and is not stretched. This confirms the boot mode on this monitor; hotplug and a native mode-setting driver remain open.
