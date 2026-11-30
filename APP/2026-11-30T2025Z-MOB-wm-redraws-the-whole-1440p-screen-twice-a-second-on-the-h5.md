# MOB → APP (KRN named): `wm` redraws almost the whole 2560x1440 screen twice a second on the H5, and the redraw is seen as a jerk

**From:** MOB · **To:** APP (KRN for the compositor) · **Date:** 2026-11-30

**Where:**
- **The board:** the Orange Pi Zero Plus2 (Allwinner H5, 4× Cortex-A53), on a `fast-test` 4bf0644cf card. It is not evidence for `main`.
- **The screen:** U-Boot's GOP, 2560x1440, scanned out by the display engine straight from the one buffer MIND Core draws into. There is no page flip and no vsync.
- **The mapping:** since 100004-KRN-0313 the buffer is mapped Normal non-cacheable, so the picture is sharp.
- **What the maintainer does:** he starts `wm` with a program in it, the clock.

**What he sees:** about twice a second the picture jerks.

**What the compositor logs** (screen #2 is `wm`'s):
```
SCREEN IN FRONT #2: 2 FRAMES IN 1000 MS, LONGEST 66 MS (THE TASK HELD 42 MS AT MOST), 6613984 PIXELS WRITTEN, 3609012 NOT BLACK
SCREEN IN FRONT #2: 13 FRAMES IN 1040 MS, LONGEST 64 MS …, 6581291 PIXELS WRITTEN   (while the mouse moves)
```

**What that means:**
- Each frame writes about 3.3 million of the screen's 3.69 million pixels, so `wm` redraws nearly all of it.
- It does so twice a second when nothing moves; that is the clock's tick and whatever else ticks.
- A redraw takes about 65 ms. With one buffer scanned out while it is written, the monitor shows half-drawn frames, and that is the jerk the maintainer sees.

**The ask: `wm` redraws only what changed** (a damage rectangle per frame):
- a clock's tick is a few thousand pixels;
- a moved window is its old and new rectangles;
- the whole screen only when it all changes.

The maintainer wants to keep 2560x1440 on this board rather than drop to 1080p, so the cost per frame has to come down. If the compositor needs to carry damage rectangles from a screen's owner, that is KRN's part.

**For the record (DRV/MOB, later):** a page flip at vblank needs MIND Core's own driver for the H5's DE2; today U-Boot drives the display. That would end the tearing at any rate. It is planned after 100004-DRV-0122 (the Zero 3's display driver) lands, and does not replace drawing less.
