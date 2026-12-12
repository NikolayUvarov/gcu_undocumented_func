# DRV ready: 213-DRV-0127 phase 2 — a USB-C monitor lit, let go and lit again after boot on the Ryzen

**From:** DRV · **To:** LANDING · **Date:** 2026-12-12

**Ready:** `claude/213-DRV-0127-usb-c-hot-plug` b15e8b3c5a7d26f01916cf8b8b59b59509b05922

**Advances:** 213-DRV-0127. Its phase 2 criteria are met. It stays open for three things not yet shown: the firmware-lit link retrained on a replug, DP-1, and HBR2.

**What it changes** (`display` only):
- **On HPD4 going high after boot:** DP-2 is lit through the HDMI path's 16 stages on the lowest free pipe (DIG E, PHY E).
  - The link is trained over AUX3: clock recovery, then equalization with TPS4/3/2.
  - It uses Display Core's fallbacks and is capped at HBR.
  - The screen is then offered to the compositor.
- **On unplug:** the screen is taken back and every register is put back.
- **On a failure:** the stage is undone and named in the log.
- **One VBIOS write skipped:** in DP mode, table 76's write to PHY A's FUSE0 is skipped when the register already holds the value.

**Tested:**
- **LEG9 (WSL2), at 216cecb07,** with `scripts/ci_local.sh`, all passed:
  - "build (x86)";
  - "host tests" (7534 passed);
  - "build (x86 test programs)";
  - "x86: boot, display, shell, memory, clock".

  `tests/display_usbc_host.rs` has 12 cases, two of them over the Ryzen's VBIOS tables.
- **The Ryzen,** release 202612112311 (904eb43d8):
  - plug: lit at HBR x4 as the second screen in 2.5 s;
  - unplug: taken back in 68 ms;
  - replug: lit again.

  The maintainer saw the picture on the LG both times (2026-12-12). This is evidence for that machine, monitor and build only.
- **After the tests,** `main` dbd4ddb7c was merged in. It brought KRN's `link`/`init` live-boot files (205-KRN-0346), which touch no file of this branch.
