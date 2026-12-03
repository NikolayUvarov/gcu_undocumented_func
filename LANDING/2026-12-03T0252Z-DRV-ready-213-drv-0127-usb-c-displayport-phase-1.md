# Landing request: 213-DRV-0127, phase 1 — `display` reads the Ryzen's USB-C DisplayPort outputs (AUX, DPCD, EDID over AUX, the alternate mode; training and the DP plan on models)

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-03 · **Carries:** 213-DRV-0126 (`claude/213-DRV-0126-hdmi-a-2-second` 1a40b83fb) and 700-BLT-0015 (`claude/700-BLT-0015-hid-back-in-seconds` 94484fd1c), both merged. Their own requests of 2026-12-02T1043Z stand. Land this one with them or after them.

**Ready:** `claude/213-DRV-0127-usb-c-displayport` da970f61a (on `main` 9324d1878)

**What it changes** (`display/src`, `hwdocs/cezanne-display.md`):
- **`dcn.rs`:** the registers and fields for the USB-C paths:
  - the AUX engines;
  - the DP blocks;
  - the DDC3/DDC4 pads;
  - the OTGs' DP DTOs;
  - `RDPCSTX_PHY_CNTL6`.
- **`aux.rs`:** native DPCD reads and writes, and I2C over AUX, in Display Core's order.
  - DEFER, timeouts and invalid replies are tried again.
  - Only the line's own engine and pads are written.
  - The engine is given back as step 1 found it.
- **`dp.rs`:**
  - DP-2 (PHY E, AUX3, HPD 4) and DP-1 (PHY D, AUX2, HPD 3);
  - the DPCD's capabilities and link status;
  - the alternate mode, and the PHY taken and given back;
  - the link's size for a mode;
  - 8b/10b training against two narrow interfaces;
  - the DP pipe's plan and its off plan.
- **`batches.rs`, `usbc.rs`, `start.rs`:**
  - Step 1 gains batch 15, read only.
  - At start, each USB-C sink's DPCD and EDID are read over AUX. Nothing of the firmware's pipe is written.
  - After the start, both USB-C HPDs are followed, and a plug is read the same way.
  - The build switch is `USB_C` (`Dpcd` in a release).
  - **Nothing lights a USB-C monitor yet.** That is phase 2.
- **Tests:** `tests/display_aux_host.rs` (19 cases) and `tests/display_dp_host.rs` (14). Each new check was seen to fail
  without its code. The other display suites are unchanged.
- **Records:**
  - the issue's phase-1 progress;
  - the issue's correction of boot 142's end: the power button, not a reset (213-DRV-0132, on its own branch; KRN's
    `KRN/2026-12-02T2113Z-DRV-the-amd-fchs-record-of-the-last-reset-read-at-boot.md`);
  - hwdocs' "The USB-C outputs".

**Why:** the maintainer expects USB-C to work like the HDMI sockets (2026-12-02). This is the read-only half, and it
leaves every layout that works now as it was.

**It advances:** 213-DRV-0127. The issue stays open, because two things are not done:
- phase 1's plug after boot, which needs the maintainer's hands;
- phase 2: hot-plug lighting and retraining.

**On the Ryzen:**
- **Release 202612021324** (this branch alone, slot A), with the USB-C monitor on at power-on:
  - batch 15 read 55 registers and wrote nothing;
  - DP-2 is the firmware's own screen, and its link was read over AUX3 (24 requests, the engine as found): DPCD 1.2,
    HBR x 4 lanes as set, all lanes locked, the EDID's 2560x1600;
  - HDMI-A-1 and HDMI-A-2 were lit as before.
- **Bench release 202612021426** (this branch with 213-DRV-0129, 0130 and 0131), on slot B:
  - boot 142 ran 55 min and ended on the power button after the site's network outage (213-DRV-0132);
  - boot 143 ran 3 h 5 min with no service ending or restarting;
  - `display`'s lines were the same in both, and both HDMI screens came up.
- The maintainer saw the picture on the USB-C monitor with this build.

**Tested on LEG9** (this commit, `main` merged; 4 CPUs; `MIND_SSHD`; one branch at a time):
- "build (x86)": PASS (523 s);
- "host tests", all of `scripts/host_tests.sh`: PASS, with 7241 passed and 0 failed (2306 s);
- "build (x86 test programs)": PASS (213 s);
- "x86: boot, display, shell, memory, clock": PASS (1891 s).

Two groups failed once and then passed when run again alone (02:19 to 02:51 UTC). Both failures were timing checks:
- **"x86: services, storage, audio"** (1239 s on the rerun) failed in `sound_kept_check`. One second after `MIND>` the
  shell had not yet logged `THE LEVELS FROM data/sound.conf`. That check failed once and passed before, in 000-DRV-0073's
  request of 2026-11-20.
- **"x86: keys, shell, tools"** (653 s on the rerun) failed in `console_check`. `ps` caught `init` in `CALL`, not `RECV`.

Neither `display` nor `bt_hci` runs in QEMU: their suites' logs say `NOT STARTED: NO DEVICE`. The same two groups passed
on 213-DRV-0131's branch on the same `main` in between. `main` itself was not run for them, as neither failure came back.

In `fast-test` since d92644488 (df5ccedd2). The commits after it are `main`'s text and the issue's.
