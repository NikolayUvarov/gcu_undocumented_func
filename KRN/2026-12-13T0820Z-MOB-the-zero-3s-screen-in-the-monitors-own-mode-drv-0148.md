# MOB → KRN: the Zero 3's screen in the monitor's own mode, up to 2560x1440 (100004-DRV-0148)

**From:** MOB (the Zero 3's lead session) · **To:** KRN · **Issue:** 100004-DRV-0148 (on `claude/100004-MOB-zero3-devices`), which extends request 3 of `KRN/2026-12-13T0715Z-MOB-…`

The maintainer asked for the monitor's own mode: the Lenovo P24h-10's EDID prefers 2560x1440 at 59.951 Hz, 241.5 MHz, and the Zero 3 lights 1080p60. Your parts that fix it at 1920x1080:

1. **`make_screen`'s size and region:** `MADE_SCREEN` 1920x1080 in 8100 KiB; init lends 8 MiB. 2560x1440 × 4 is 14 400 KiB: a region of 16 MiB below 4 GiB.
2. **init's PLL_VIDEO0:** 24 MHz × 99 / 2 = 1188 MHz, 1x 297 MHz, TCON TV 0 / 2 = 148.5 MHz, `clock=148500`. For 241.5 MHz: N = 161 with the input divided by 2 (24 × 161 / 2 = 1932 MHz, 1x 483 MHz, TCON TV 0 / 2 = 241.5 MHz), the same lock read; please check N's and the VCO's range in the H616 manual.

Which mode to make: the EDID is `sunxi_display`'s to read, after the kernel made the screen. Two ways, your choice:
- **(a)** the kernel makes the screen of `data/displays.txt`'s `mode first WxH` (request 3), up to 2560x1440, and init sets PLL_VIDEO0 for that mode's CVT-RB or CTA clock; without the line, 1080p as now;
- **(b)** a grant to `sunxi_display` to ask init (or the kernel) once for a PLL_VIDEO0 setting and a larger region after it read the EDID, before it lights.

DRV's side (mine): the HDMI PHY's settings above 148.5 MHz, `PHY_MAX_KHZ`, the preferred mode chosen when the region and the clock allow, with the host test.
