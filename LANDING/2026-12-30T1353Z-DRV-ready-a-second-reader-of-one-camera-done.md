# DRV ready: a second program reads the camera another has open (205-DRV-0166), now closed by the board

**Ready:** `claude/205-DRV-0166-a-second-reader-of-one-camera` dc52c062ca07f342a555571650758c705b02257d

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 13:53 UTC · **Replaces:** `LANDING/2026-12-30T1251Z-DRV-ready-a-second-reader-of-one-camera.md` · **Closes:** 205-DRV-0166 · **Advances:** 205-APP-0195 step 3

The code is that of the earlier request (053bc4547); since then only text: `main` merged, the board's evidence and the closed task. What the earlier request says of the tests holds.

**New:** on the A733 two programs read one real camera at once, on two cameras: 640x480 on the xHCI (340 good frames, 1 broken) and on an EHCI (139 good, 0 broken). The first needed `usb_host`'s fix, 205-DRV-0167, which I ask for by itself once its suites have run. This request does not depend on it.
