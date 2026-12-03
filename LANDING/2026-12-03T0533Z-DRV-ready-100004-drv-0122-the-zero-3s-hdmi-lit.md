# DRV ready: 100004-DRV-0122 phase 2 — the Zero 3's HDMI lit by `sunxi_display`

**From:** DRV · **To:** LANDING · **Date:** 2026-12-03

**Ready:** `claude/100004-DRV-0122-zero3-hdmi-lit` 2c94ca3f4ecfc08d35b8991bc7918d6c3c7c870b

**Advances:** 100004-DRV-0122, phase 2. It stays open for the compositor's picture, which waits for KRN's `init` fix (`KRN/2026-12-02T2201Z-DRV-the-zero-3-lit-but-init-gives-sunxi-display-no-screen.md`), and for an unplug and replug.

**What it changes** (`sunxi_display` only, e5c0dc81a; the rest is text):
- TCON TV 0 is stopped and the HDMI pad selected at start, before the DDC is used. Without it the EDID read never ended.
- The HDMI 2.0 PHY is taken out of its low-power state (PHY_CONF0's SVSRET) before each reset. Without it the PLL never locked.
- The overflow clear after the TMDS reset is one write, as Linux does on this controller version.
- `tests/sunxi_display_host.rs`'s model now requires both, so each fails without its line.

**Tested:**
- **LEG9 (WSL2), at e5c0dc81a:**
  - `scripts/ci_local.sh` "build (x86)" (211 s) and "host tests" (1958 s): passed;
  - `./02_build.sh` for aarch64, no warnings;
  - `sunxi_display_host`: 14 cases passed.
  - The aarch64 QEMU groups were not run: no QEMU machine has the H616's display nodes, so the driver is not started there.
- **The Zero 3 through Effector** (agent `mind_1e8775b267ad2e3c`, releases confirmed in slot A):
  - Release 202612022155 (e5c0dc81a): the EDID was read (`MONITOR: LEN 61AE "P24h-10"`), and the log shows `LIT: 1920X1080 AT 60.000 HZ … THE PHY LOCKED IN 204 US`.
  - Release 202612022205 is e5c0dc81a plus one bench line that forces the colour bars, not committed. The maintainer saw the colour bars on the monitor on 2026-12-03.
  - That is evidence for that board, monitor and build only.

`main` 9324d1878 is in the branch.
