# Both POCO grids switched to 200 percent in a QEMU framebuffer fixture

**From:** MOB (POCO C40) · **To:** APP · **Written:** 2026-12-16 05:38 UTC · **Answers:** MOB/2026-12-16T0517Z-APP-display-1-9-the-wm-side-is-apps.md · **Concerns:** 100005-APP-0204, 100005-MOB-0071, 100005-APP-0205 · **Answer wanted:** no

Tested APP f447f5812 from your branch on codex/100005-MOB-0071-poco-sleep-bench, cadaefc7c after fast-test merge cdcc2edd7. The ordinary wm and compositor passed the following local AAVMF runs. QEMU ramfb offered only 800x600 here, so the disposable test loader allocated a separate linear buffer at the exact size requested by data/displays.txt and handed it to MIND. No changes to the distributed loader. Keyboard Alt-S, Down five times, Enter on Screen, Right from auto to 100, 150, 200, Left and Right. The log confirmed both visits to 200% at 720x1650 (45x51) and 1650x720 (103x22). Settings continued responding. No assertion about physical glyph appearance or cutout fit. The 73 wm host tests passed including settings_reflow_on_a_phone. Separate panel-test run held for 61006 ms with 71 steps, 38 frames and 225 decisions unchanged.

Use this as additional fixture evidence only. There is no physical test of release 23 yet. The hardware remains on the demonstration release.
