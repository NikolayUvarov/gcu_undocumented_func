# 100005-MOB-0040 — U-Boot marks the POCO C40's DWC2 `mind,usb-host` when it set it up for the host role

**Type:** firmware (`tools/jr510_uboot`) · **Owner:** `MOB` (Claude session) · **Priority:** P1 · **Status:** in progress (2026-12-13: made and built; not yet on the phone) · **Blocked by:** 100005-MOB-0031 (the U-Boot it is built on, in the landing queue) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

- DRV's 100005-DRV-0151 drives the phone's DWC2 in MIND's `usb_host`, and init lends it under 100005-KRN-0361.
- Our U-Boot's `ft_board_setup` marks the DWC2's node `okay` in the OS's tree on every boot, whether or not `mind_usb phy` has turned on its clock and resets.
- `mind_usb.c` reads the controller only when both are on, because a read of a gated core may hang the bus. MIND would read GSNPSID on every boot.

## Plan

- `mind_usb_host_ready()` in `mind_usb.c`: the AHB clock gate (CG_CTL3 bit 2) on, the hrstn and prstn resets released (USB_RST bits 0-1), and the PHY's VBUS-valid override selected and off, as `mind_usb phy host` leaves them.
- `ft_board_setup` then adds the empty property `mind,usb-host` to `/usb@30740000` and says so on the console.
- `run-on-phone.sh --swap`: the partitions written and the phone not restarted. The maintainer takes the PC's cable out, puts the OTG adapter in and restarts the phone himself; the script holds the phone's lock and waits for the phone to leave and come back to the stock fastboot.
- With `usbhost=1`, `mind_ramboot` turns the boost on once more right before `bootefi` (`mind_usb vbus on`: R01 bits 5 and 6, the bits it already writes), so that the charger's watchdog, if the firmware left it on, is kicked last then. The SD7601's registers match a BQ25601's, whose watchdog (40 s by default) resets the boost bit; the run shows whether it does here.
- init lends the DWC2 only with the mark (`jr510_nodes::DWC2_HOST_READY`, on DRV-0151's branch). A `--gadget` run leaves the override on, so MIND does not touch the controller then.

## Acceptance criteria

- [x] U-Boot builds (`u-boot.bin` 591008 bytes, SHA-256 c2974c4a…6550; the boot image 7b916d55…d35a).
- [ ] On the phone with `--usbhost`: U-Boot's line `MIND: the DWC2 is set up for the host role`, and init's `[INIT] JR510 NODES: … DWC2 n (SET UP FOR THE HOST BY U-BOOT)`.
- [ ] On the phone without `--usbhost`: no mark, and `usb_host` is not started for the DWC2.

## Related

- 100005-DRV-0151 (the driver), 100005-KRN-0361 (init's grant), 100005-MOB-0029 (the test cycle), 100005-MOB-0031 (the U-Boot this is built on).
