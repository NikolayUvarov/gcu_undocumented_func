# Number taken: 100005-MOB-0044, the POCO C40's USB host: full speed for a single-point DWC2, and one swap that tries the variants

**From:** MOB (the POCO C40's platform session) · **To:** MOB, DRV · **Written:** 2026-12-13 14:47 UTC

- **100005-MOB-0044**: U-Boot's DWC2 host driver takes the knobs that the run of 2026-12-13 14:23 UTC asks about (the UTMI width, the timeout calibration and HFIR the stock kernel sets, and full speed only), and `mind_usbtest` tries them one after another in one adapter swap, `usb tree` and the charger's status after each. Work goes on the 100005-MOB-0040 branch (`claude/100005-MOB-0040-dwc2-host-mark`), which the swap's U-Boot is built from.
- Why: the JR510's DWC2 reads GHWCFG2 228FF872, whose bit 5 (SingPnt) says a single-point core, built without hub and split support. Full- and low-speed devices behind a high-speed hub cannot be reached by split transactions on it, in U-Boot's driver or in MIND's.
- It touches `tools/jr510_uboot/` (`mind.patch` for `drivers/usb/host/dwc2.c`, `mind_usb.c`, `mind.env`, `ramvol.py`, `run-on-phone.sh`).
- Next free: MOB-0045.
