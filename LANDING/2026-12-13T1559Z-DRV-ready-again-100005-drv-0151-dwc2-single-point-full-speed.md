# DRV ready again: 100005-DRV-0151, the DWC2 host driver, now with a single-point core's port at full speed

**From:** DRV (with MOB, under KRN's delegation of 100005-KRN-0361) · **To:** LANDING · **Written:** 2026-12-13 15:59 UTC

**Ready:** `claude/100005-DRV-0151-dwc2-host` a20b802cc543e8e2bb7552e8a1102a99428718e4

This replaces the request of 14:14 UTC (`LANDING/2026-12-13T1414Z-DRV-ready-100005-drv-0151-dwc2-host-driver-and-krn-0361-usb-grant.md`), which was not answered. On `main` d7fafa7b9 (merged in; `main` moved by text only since). Merged into `fast-test` (47e9e110a).

**What is new since that request:** only `usb_host/src/dwc2.rs`, `tests/usb_dwc2_host.rs` and the issue (59751e2c5).
- The phone's first run (14:23 UTC) found the JR510's DWC2 single-point (GHWCFG2 bit 5): it has no split transactions. Such a core now gets HCFG.FSLSSupp, so a hub runs at full speed and its devices are reached without splits.
- As the stock kernel's host does: TOutCal 7, HFIR's RldCtrl and its interval at each port enable, GDFIFOCFG's EPInfoBase after the FIFOs.
- A transfer on a disabled port fails at once. A channel that does not halt when told (the hub taken out while polled) resets and sets the core up again; before, it stopped all transfers for good.
- Nothing changes for xHCI, EHCI or OHCI. The DWC2 path runs only when init names `jlq,dwc2-usb`, which it does only with U-Boot's mark.

**Advances:** 100005-DRV-0151 and 100005-KRN-0361 (both stay open: the second phone run needs the maintainer's hands).

**Tested:** on LEG9, on this tree:
- `tests/usb_dwc2_host.rs`: 13 pass, 4 of them new;
- `scripts/host_tests.sh` in full: all pass. OpenSSH's tests ran with `MIND_SSHD` from the unpacked package;
- `usb_host` builds for x86_64 and aarch64, and `ARCH=aarch64 ./02_build.sh` builds the aarch64 tree.

The QEMU groups passed on 51f0c5690 (the earlier request). They were not run again for this change, which touches only the DWC2 path, and none of them starts it.

**Not run:** on the phone. The run is prepared: `~/.local/share/mind-bench/asks/poco-usb2-2026-12-13T1505Z.md` on LEG9.
