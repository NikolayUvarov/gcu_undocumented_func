# DRV ready: a high-speed camera's wide packets on an xHCI, and how such a camera is stopped (205-DRV-0167, 205-DRV-0168)

**Ready:** `claude/205-DRV-0167-a-high-speed-cameras-wide-packets` ce5a161fa1ecee3aa270f69e350e73d5fce1f99c

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 14:05 UTC · **Closes:** 205-DRV-0167, 205-DRV-0168 · **Advances:** 205-DRV-0157

`usb_host` only gave frames from a camera with one packet a microframe. A stream of two or three now has a ring of 4 ms and is looked at while its bytes are copied, and the bytes leave DMA memory by loads of 32. A camera's endpoints are dropped before it is told to stop: told amid its own packets, the A733's camera stopped answering altogether. A stream that plays keeps its order (000-DRV-0081).

**Changed:** `usb_host` (`isoch.rs`, `spill.rs`, `xhci.rs`, `main.rs`, new `words.rs`), `video_gw/src/main.rs`, four host tests, `hwdocs/a733-usb.md`. No interface or ABI change.

**Tested on LEG9 at c992dcd3c** (what follows it is text and `main`'s text):
- host tests: `usb_isoch_host`, `usb_spill_host`, `usb_words_host`, `usb_close_host`;
- x86 suites `usb`, `usbaudio`, `usbload`, `cameras`: PASS;
- the aarch64 build.

**On the A733:** 640x480 YUY2 at 30 a second 193 good frames and 0 broken, 1280x720 at 10 75 and 0; six closes, all answered.

**Beside other requests:** merges with 205-DRV-0166's branch without a conflict in code; both change rows of `issues/README.md`.
