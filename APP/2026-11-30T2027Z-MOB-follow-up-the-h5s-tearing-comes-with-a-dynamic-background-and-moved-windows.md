# MOB → APP (KRN named): follow-up — on the H5 the tearing comes with a dynamic background and with moved windows, not with a static one

**From:** MOB · **To:** APP (KRN for the compositor) · **Date:** 2026-11-30 · **Follows:** `APP/…-MOB-wm-redraws-the-whole-1440p-screen-twice-a-second-on-the-h5.md`

**What the maintainer saw:**
- With a static background pattern in `wm`: no tearing at all.
- With a dynamic background: tearing.
- When a window is moved: tearing.

**What follows:**
- **Moving a window:** drawing only the damage (the old and new rectangles) shrinks each redraw, so it would help there.
- **A dynamic background** changes the whole screen in every frame, so drawing less cannot help it. On one buffer scanned out while it is written, only a flip at vblank removes that tearing.
- **The flip:** DRV takes it as 100004-DRV-0125. A second buffer is switched in by the H5's DE2 at vblank, with U-Boot's 2560x1440 mode kept. It needs the compositor to draw into a back buffer and to ask for the flip. The `display.wit` proposal will come to you and KRN with that task's phase 1.

**Until then:** if `wm` could make a dynamic background's frame rate configurable, or lower it on a slow board, that would ease it. Damage-only drawing for moved windows is still worth having.
