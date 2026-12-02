# 213-DRV-0126 — `display`: HDMI-A-2 lit as a second screen when the firmware's own screen is on HDMI-A-1

**Type:** driver (`display`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-02; code on `claude/213-DRV-0126-hdmi-a-2-second`) · **Blocked by:** — · **Main task:** [213](213-amd-ryzen-pc.md) · **Roadmap:** the drivers track · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

**Seen on 2026-12-02**, the Ryzen running release 202612020712 (`main` 00d228792), with no monitor on the USB-C output:
- The firmware's GOP drives HDMI-A-1: the maintainer's TRG 34" "KQ34C144C" at 3440x1440, `GOP 0: 3440x1440 STRIDE 3456 ... FB 0x00000000D0000000`.
- A second monitor is on HDMI-A-2: TFG "HD", 1366x768 at 59.79 Hz, 85.5 MHz.

`display` read both EDIDs, then:
```
STEP 3'S MODE: 3440x1440 AT 324000 KHZ IN Hdmi SIGNALLING, THE EDID'S PREFERRED TIMING
STEP 3 NOT RUN: PHY A (HDMI-A-1) IS ALREADY DRIVEN
HDMI-A-2: SECOND HDMI RUN NOT MADE (SECOND_HDMI FULL): THE FIRST SOCKET'S FIRST LIGHT IS NOT IN PLACE
```
The big monitor was lit and the second one stayed black.

**The cause in the code.**
- `start::choose` takes HDMI-A-1 first whenever both sockets have a monitor. Step 3 on it is refused, because the firmware's one back end is PHY A (`light::assess_for`'s `HdmiDriven`).
- HDMI-A-2 is then only a *second* HDMI run, which waits for HDMI-A-1's first light. That light is never made, so HDMI-A-2 stays dark.
- Earlier cases ([213-DRV-0078](../issues-done/213-DRV-0078-a-display-driver-for-the-ryzens-radeon.done), [0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done), [0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done)) all had the firmware on DP-2 (the USB-C output, PHY E).

**A second cause, found while reading it.** A screen's pixels may overlap the GOP's own frame buffer.
- The second screen's pixels are BAR 0's slot 5, [0x1000000, 0x2400000). init grants that range "past the GOP's screen ([0, 0xFA0000))", the 2560x1600 GOP of DP-2.
- A 3440x1440 GOP at a pitch of 3456 fills [0, 0x12FC000) of BAR 0, which includes the first 3 MiB of slot 5.
- If a picture went to slot 5, it would overwrite the bottom 227 lines of the big monitor, and the compositor's first screen would overwrite the start of that picture.
- Slot 7, the third screen's pixels at [0x2400000, 0x3800000), is clear of that frame buffer.

With the USB-C monitor attached (boot of 2026-12-02 09:18 UTC), the GOP is on DP-2 at 2560x1600. On that boot `main`'s `display` lit HDMI-A-1 as the second screen and HDMI-A-2 as the third, as 213-DRV-0113 does. That layout must keep working.

## Plan

1. **The firmware's socket** (`light::firmware_socket`), told from step 1 as `assess_for` tells the firmware's pipe: step 1 read in full, one timing generator running, and one board back end enabled, which is a socket's PHY.
   - That socket is the compositor's first screen. `display` writes nothing there, never reads its EDID and never runs a stage there.
   - `start::choose` takes the other socket first when its monitor is in, as display's first run, on the lowest free pipe with its own front end. `assess_for` already allows this, since only the output's own PHY must be free.
   - No second HDMI run is made on the firmware's socket, and the log says why.
   - The follower names a plug or unplug of the firmware's socket and runs nothing for it. After the other socket's unplug, a plug there lights it again.
2. **The screen clear of the firmware's surface** (`light::firmware_surface`, `light::screen_for`, `Screen::clear_of`).
   - The firmware's surface is its HUBP's address, its pitch and its viewport's height, read in step 1, at 4 bytes a pixel.
   - The production order now reads the address too: `DCSURF_PRIMARY_SURFACE_ADDRESS` and `_HIGH` join `batches::USED`.
   - A run takes the second screen, or the third when the firmware's surface reaches into slot 5.
   - A second run is refused if its screen is not clear.
   - A run on the third screen past first light needs slots 7 and 8 granted.
3. **Table 12's write of PHY A's `RDPCSTX_PHY_FUSE0`** (which the Ryzen's table 12 makes for every PHY) with PHY A the firmware's.
   - Left unmade where the register holds the value, as it already is when PHY A is lit by display or off the route. Otherwise refused.
   - Every other write to PHY A is refused as the firmware's.
4. On the Ryzen: one release with the USB-C monitor attached, to show the three-monitor layout unchanged. Then, with the maintainer's hands, one boot without the USB-C monitor, to show this task's case.

**Asked of KRN, not done here.** init could grant slot 5 past the GOP's actual frame buffer, from the boot information's stride and height, instead of past the 2560x1600 one assumed. Until then, with a GOP wider than 0x1000000 bytes, display has one driver screen, the third.

## Acceptance criteria

On the model (host cases, not proofs: MC-12.2):
- [x] With the GOP on HDMI-A-1 (3440x1440, pitch 3456) and a monitor in each socket, the release lights HDMI-A-2 on pipe 1 with front end B, in its EDID's 1366x768.
  - Its picture is in slot 7, offered through slot 8 as its own screen.
  - Nothing of HDMI-A-1's blocks or pipe 0 is written, and the GOP's watched registers read as found.
  - HDMI-A-1's EDID is never read.
- [x] The GOP's monitor taken out and put back is named and nothing runs. HDMI-A-2 taken out is taken back whole; put back, it is lit again.
- [x] With HDMI-A-2 empty at start nothing is lit, as before. A monitor plugged into HDMI-A-2 later is lit.
- [x] The screen is the second unless the firmware's surface reaches into slot 5. A second run whose screen is not clear is refused.
- [x] Table 12's write of PHY A's FUSE0 with PHY A the firmware's is left where it holds the value and refused otherwise, on synthetic tables and on the Ryzen's own when `MIND_AMD_VBIOS` names its image.
- [x] Every earlier case unchanged: the firmware on DP-2, both HDMI sockets lit (the display host suites).

On the Ryzen (MC-12.1):
- [x] With the USB-C monitor attached, the release lights HDMI-A-1 and HDMI-A-2 as before (the log). Release 202612020928, below.
- [ ] With no monitor on USB-C at boot, the log shows HDMI-A-2 lit and offered, and the compositor shows frames on that screen.
- [ ] The maintainer's look at the second monitor.

## Progress

**2026-12-02, the code** (branch `claude/213-DRV-0126-hdmi-a-2-second`, ae0384f01): plan items 1 to 3.
- `light.rs`: `firmware_socket`, `firmware_surface`, `screen_for`, `Screen::clear_of`, `Refusal::FirmwareSurface`. `prepare_on` takes the screen, and the FUSE0 write is left where PHY A is the firmware's.
- `start.rs`: `choose`, `start`, `step3` (the third screen's slots), `second_run` (its screen clear), and the follower's plugs on the firmware's socket.
- `batches.rs`: `USED` gains the two address registers, so step 1 reads 8 more registers (151 on the Ryzen).

**The host cases** (`tests/display_light_host.rs`, `tests/display_batches_host.rs`):
- Eight new cases in the light suite, and the batches suite's `taken` now includes the screen, with the wide GOP's state. Each new check was seen to fail with its code taken out.
- The display suites: light 107 (with `MIND_AMD_VBIOS` naming the Ryzen's image, its own tables included), batches 19, hpd 9, ddc 10, display 16, atom 11, picture 6, screen 4, taps 5. All passed.
- `scripts/host_tests.sh` whole, at ae0384f01, on LEG9: exit 0, 308 Rust results, 7185 passed, none failed. The cases needing the Ryzen's image printed SKIPPED there.
- `scripts/ci_local.sh`, the groups `build (x86)`, `build (x86 test programs)` and `x86: boot, display, shell, memory, clock`, at 9ab1144b7 (the code of ae0384f01), on LEG9: all PASS.

**Release 202612020928 on the Ryzen** (the server's `update_agent`, slot A confirmed; `init`'s `BUILD: BRANCH claude/213-DRV-0126-hdmi-a-2-second, COMMIT ae0384f01ba6`). All three monitors were attached, so the GOP was on USB-C: `USING GOP 0: 2560x1600 STRIDE 2560`.
- Step 1 read 151 registers. HDMI-A-1 was lit in 16 stages on OTG1 and offered: `[COMPOSITOR] SECOND SCREEN 3440X1440, PITCH 13824`.
- HDMI-A-2 was lit as the second run: `HDMI-A-2: SECOND HDMI RUN ON OTG2 Lit: 16 STAGES IN PLACE, ... OFFERED AS THE THIRD SCREEN THROUGH SLOT 8` and `[COMPOSITOR] THIRD SCREEN 1366X768, PITCH 5632`.
- Every stage reported the firmware's pipe unchanged, and both watches were clean.
- This task's own case (no USB-C monitor at boot) needs that monitor taken out for one boot. It has not run on the Ryzen yet.

## Related

[213](213-amd-ryzen-pc.md); [213-DRV-0112](../issues-done/213-DRV-0112-display-a-monitor-on-the-ryzens-other-hdmi-socket.done) (HDMI-A-2's run); [213-DRV-0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done) (both sockets, the third screen); KRN's [213-KRN-0285](213-KRN-0285-three-screens-a-client-of-the-compositor-per-driver-screen.md) (slots 7 and 8) and [213-KRN-0271](../issues-done/213-KRN-0271-displays-grant-for-first-light.done) (slot 5's grant).
