# 100004-DRV-0148 — The Zero 3's screen in the monitor's own mode, up to 2560x1440 at 60 Hz

**Type:** driver, with `init` and the kernel (KRN's part asked) · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-13: what limits the mode found; the plan) · **Blocked by:** KRN's part numbered 100004-KRN-0373 and delegated to MOB: way (a), a fixed table in `common/` shared by the kernel and init (1080p at 148.5 MHz, 2560x1440 CVT-RB at 241.5 MHz), each entry's N, input divider and VCO checked against the H616 manual with its section and page cited (`hwdocs/` has no H616 manual: to be obtained) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H, G · **Constitution:** MC-1.5, MC-12.1, MC-12.3

## Problem

The maintainer (2026-12-13): the Zero 3 shows 1920x1080 on the Lenovo P24h-10, whose own mode is 2560x1440. `sunxi_display` reads the EDID (`PREFERRED 2560X1440 AT 59.951 HZ, 241.500 MHZ`) and lights the CTA-861 1080p60 instead. Four things fix it at 1920x1080 today, each by design of the first phase:

1. **The kernel's first screen** is `MADE_SCREEN`, 1920x1080 (100004-KRN-0321); the compositor and `sunxi_display` take that size (`screen=1920x1080`).
2. **`init`'s clocks:** PLL_VIDEO0 at 24 MHz × 99 / 2 = 1188 MHz, its 1x output 297 MHz, TCON TV 0 at 297 / 2 = 148.5 MHz, passed as `clock=148500` (100004-KRN-0320, `sunxi_display/src/ccu.rs`).
3. **The driver's PHY table** (`hdmi.rs`, `H616_PHY`) and `mode.rs`'s `PHY_MAX_KHZ` stop at 148.5 MHz.
4. **The region** init lends is 8 MiB, the first screen 8100 KiB; 2560x1440 at 4 bytes is 14 400 KiB.

The H616's HDMI 2.0 TX and PHY go to 594 MHz; 241.5 MHz is within its HDMI 1.4 range (TMDS 2.415 Gbit/s).

## Plan

1. **KRN's part** (asked): the kernel's first screen sized by the monitor's preferred mode where it can be known before the driver, or by `data/displays.txt` (the earlier request), up to 2560x1440, in a region of 16 MiB below 4 GiB; init's PLL_VIDEO0 set for the mode's clock: for 241.5 MHz, N = 161 and the input divided by 2 (24 × 161 / 2 = 1932 MHz, 1x 483 MHz, TCON TV 0 / 2 = 241.5 MHz), its lock read as now, the clock passed in `clock=`. As the EDID is the driver's to read, the simplest order is: init reads nothing, the kernel makes the largest screen `displays.txt` allows (default the 1080p one), and `sunxi_display` asks init for a mode's clock through a new grant; the KRN session chooses.
2. **The driver** (DRV, this session): the PHY's settings above 148.5 MHz (Linux's `sun50i_h6_mpll_cfg`/`sun50i_h6_cur_ctr`/`sun50i_h6_phy_config` rows for 165 to 340 MHz, checked against the H616's), `PHY_MAX_KHZ` raised to the clock init gives, the preferred mode chosen when it fits the region and the clock; the host test's model extended to 241.5 MHz.
3. **The board:** 2560x1440 at 59.951 Hz lit on the P24h-10, `LIT:` with its lock time, the maintainer's look.

## Acceptance criteria

- [ ] KRN's part in `main`.
- [x] Host test: the PHY's settings for 241.5 MHz, the preferred mode chosen when the clock and region allow, 1080p when not (`tests/sunxi_display_host.rs`, 2026-12-13).
- [ ] On the Zero 3 with the P24h-10: `LIT: 2560X1440 …` and the maintainer sees the console at the monitor's own resolution, with the build (MC-12.1). Not claimed until seen.

## Related

- [100004-DRV-0122](../issues-done/100004-DRV-0122-the-zero-3s-hdmi-display.done), [100004-KRN-0324](100004-KRN-0324-the-screens-mode-chosen-by-the-user.md).
