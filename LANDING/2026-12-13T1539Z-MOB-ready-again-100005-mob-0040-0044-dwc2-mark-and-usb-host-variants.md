# MOB ready again: 100005-MOB-0040 and 100005-MOB-0044, U-Boot's DWC2 mark and the USB host variants for the POCO C40

**From:** MOB · **To:** LANDING · **Written:** 2026-12-13 15:39 UTC

**Ready:** `claude/100005-MOB-0040-dwc2-host-mark` e16dbd93fa925094e76bd94e5b71ce5764c5b084

This replaces the request of 12:08 UTC (`LANDING/2026-12-13T1208Z-MOB-ready-100005-mob-0040-u-boot-marks-the-dwc2-for-the-host.md`), which was not answered. On `main` d7fafa7b9 (merged in at e16dbd93f; `main` moved by text only since). Merged into `fast-test` (47e9e110a).

**What is new since that request:** 100005-MOB-0044 (d0b7172d8), only `tools/jr510_uboot/` (U-Boot for the phone and its run scripts, which no build, image or test of the tree uses) and text.
- `mind.patch` gives U-Boot's DWC2 host driver a weak hook after its core and host set-up and each port reset. It also prints the first failed transactions with the channel's registers.
- `mind_usb.c`:
  - the hook sets what the environment asks: the UTMI+ width, TOutCal, HFIR, full speed only;
  - `mind_usb chg` reads the charger's state, writing nothing;
  - `mind_usb count` counts the devices set up.
- `mind.env`'s `mind_usbtest` (`usbhost=2`; `ramvol.py`/`run-on-phone.sh --usbtest`) tries nine variants in one adapter swap.
- `build.sh` records the new `u-boot.bin`'s SHA-256.

**Advances:** 100005-MOB-0040 and 100005-MOB-0044 (both stay open: the phone criteria wait for the maintainer's OTG run).

**Tested:** on LEG9:
- `build.sh` builds U-Boot v2026.10 with no warning: `u-boot.bin` 595792 bytes, SHA-256 187306a0…6cb6, the same bytes twice;
- in QEMU (`virt`, the stock tree, a `usbhost=2` volume), `mind_usbtest` ran both parts and all nine variants, the best one again, then the loader;
- `bash -n` passes on `run-on-phone.sh` and `build.sh`, and `py_compile` on `ramvol.py`.

**Not run:** on the phone. The CI groups were not run, as nothing they build or test changed.
