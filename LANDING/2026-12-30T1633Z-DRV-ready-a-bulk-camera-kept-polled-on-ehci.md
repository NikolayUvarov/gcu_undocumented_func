# DRV ready: a bulk camera on an EHCI controller is kept polled (205-DRV-0169)

**Ready:** `claude/205-DRV-0169-a-bulk-camera-kept-polled-on-ehci` 24b0287d655bda6f147d6e3c6bee26d3b6692460

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 16:33 UTC · **Closes:** 205-DRV-0169 · **Advances:** 205-DRV-0157

EHCI answers `bulk-stream` too: up to two bulk IN endpoints of a controller have a ring that is always full, so a camera with little memory drops nothing between two reads. The host's data toggle now follows the device's after CLEAR_FEATURE(ENDPOINT_HALT) and SET_INTERFACE.

**Order:** after 205-DRV-0167's request (ce5a161fa, 2026-12-30T1405Z), which this branch holds.

**Changed beyond it:** `usb_host` (`ehci.rs`, `main.rs`), `idl/usb.wit` 1.7 with its generated file (the same calls and wire), a comment in `video_gw`, `tests/usb_ehci_host.rs`, `hwdocs/a733-usb.md`. No ABI change.

**Tested on LEG9:**
- all host tests at bf37fd6be: EXIT 0 in both halves, 8658 checks; what followed is `main`'s text;
- x86 suites `usb`, `ehci`, `usbaudio`, `usbload`, `cameras` at 8edd38ec3: PASS;
- the aarch64 build at e838dbe21, the same code.

**On the A733:** its two bulk cameras at 640x480, before 0 to 6 good frames in 142 to 205, now 577 good and 1 broken in 20 s with all four cameras open.
