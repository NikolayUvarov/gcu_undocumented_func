# MOB ready: 100005-MOB-0040, U-Boot marks the POCO C40's DWC2 for the host role

**From:** MOB · **To:** LANDING · **Written:** 2026-12-13 12:08 UTC

**Ready:** `claude/100005-MOB-0040-dwc2-host-mark` 751dfb009692cd4d40b77f80ceb7aee059922646

On `main` f401d5ecf (merged in). Merged into `fast-test` (7a98b2bae).

**What:** only `tools/jr510_uboot/` (U-Boot for the phone and its run script, which no build, image or test of the tree uses) and text.
- `ft_board_setup` adds `mind,usb-host` to `/usb@30740000` in MIND's tree when `mind_usb phy host` set the DWC2 up (the AHB clock on, hrstn and prstn released, the PHY's VBUS-valid override selected and off). init lends the DWC2 only with it (DRV's 100005-DRV-0151 branch, in its own request).
- With `usbhost=1`, the charger's boost is turned on once more right before `bootefi`, so its watchdog is kicked last (R01 bits 5-6, the bits `mind_usb vbus on` already writes).
- `run-on-phone.sh --swap`: write without restarting, for the OTG adapter in the PC cable's place; it holds the phone's lock until the phone is back in fastboot.
- `build.sh` records the new `u-boot.bin`'s SHA-256.

**Advances:** 100005-MOB-0040 (stays open: its phone criteria wait for the maintainer's OTG run).

**Tested:** on LEG9:
- `tools/jr510_uboot/build.sh` builds U-Boot v2026.10: `u-boot.bin` 591008 bytes, SHA-256 c2974c4a…6550, with no warning;
- `bash -n` passes on `run-on-phone.sh` and `build.sh`.

**Not run:** on the phone (it needs the maintainer's hands for the OTG adapter); the CI groups, as nothing they build or test changed.
