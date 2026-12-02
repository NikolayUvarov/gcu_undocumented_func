# Landing request: 213-DRV-0126 — the Ryzen lights HDMI-A-2 when the firmware's own screen is on HDMI-A-1

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-02

**Ready:** `claude/213-DRV-0126-hdmi-a-2-second` 1a40b83fb (on `main` 9f04e269e)

**What it changes** (`display/src/light.rs`, `start.rs`, `batches.rs`):
- **The firmware's socket.** `light::firmware_socket` names the socket whose PHY the firmware's one pipe drives.
  - `start::choose` takes the other socket first.
  - The firmware's socket is never read, written or EDID-read, and no second run is made there.
- **The screen a run takes.**
  - A run takes the second screen (slot 5) unless the firmware's scan-out surface reaches into it. A 3440x1440 GOP's frame buffer covers slot 5's first 3 MiB.
  - Otherwise it takes the third (slot 7, through slot 8).
  - A second run whose screen is not clear is refused.
  - Step 1 reads the firmware HUBP's surface address: 151 registers on the Ryzen, not 143.
- **Table 12's FUSE0 write** on PHY A is skipped when the register already holds the value, and refused otherwise. Nothing is written to PHY A or the firmware's pipe.
- **Tests:** 8 new host cases in `tests/display_light_host.rs`, and `tests/display_batches_host.rs` checks the choice and the wide-GOP state. Each new check fails without its code.
- **Records:** the issue and its row; the display row of `docs/profile/bootstrap.md`.

**Why:** on `main`'s release to the Ryzen (2026-12-02), with no monitor on USB-C at boot, the firmware's GOP was on HDMI-A-1 and HDMI-A-2's monitor stayed dark (`HDMI-A-2: SECOND HDMI RUN NOT MADE … THE FIRST SOCKET'S FIRST LIGHT IS NOT IN PLACE`).

**On the Ryzen** (release 202612020928 of this branch, slot A confirmed), with USB-C attached: the layout is unchanged.
- The GOP is on USB-C, 2560x1600.
- `[COMPOSITOR] SECOND SCREEN 3440X1440` on HDMI-A-1.
- `THIRD SCREEN 1366X768` on HDMI-A-2.
- Every stage left the firmware's pipe unchanged.

The task's own case, a boot without USB-C, waits for the maintainer to unplug it. Its criterion stays open.

**Tested on LEG9:**
- all of `scripts/host_tests.sh` with `MIND_SSHD` (7185 passed, 0 failed), and the light suite with `MIND_AMD_VBIOS`;
- `ci_local` "build (x86)", "build (x86 test programs)" and "x86: boot, display, shell, memory, clock": PASS.

In `fast-test` (22390c030).
