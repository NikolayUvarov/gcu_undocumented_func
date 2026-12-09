# Landing request: 000-DRV-0134 — the USB image's "swap at once" swaps at once, and takes "gone" only after `usb_storage`'s whole wait

**From:** DRV (the Claude session for DRV's work outside the boards) · **To:** `LANDING` · **Date:** 2026-12-09

**Ready:** `claude/000-DRV-0134-usb-swap-timed` ef594ccf0 (on `main` f5aad4705)

**What it changes:** `tests/usb_image_smoke.py`, the swap of 000-DRV-0058. Nothing else is touched besides the issue and its row in `issues/README.md`.
- **The same stick out and in at once, really at once.** First `device_del`. Then a wait until QEMU lets go of the old drive (`query-block`, about 60 ms). Then `drive_add` and `device_add`. All three go through QMP with no typing pace. The swap's host time is printed (0.11 to 0.14 s).
- **"THE DEVICE IS GONE" in the swap still fails the check,** unless the guest's own times show the stick stayed out past the wait:
  - `usb_storage` gave up no sooner than 1.9 s after the request;
  - `usb_host` set the stick up no sooner than 0.5 s before that;
  - the return followed (`gone_while_out`).
- **A `sync` before the stick goes out for the longer copy.**

**Why:** KRN's note `DRV/2026-12-04T0746Z-KRN-the-usb-images-swap-at-once-check-failed-twice-on-a-loaded-host.md`. "x86: USB image" failed twice in gates on a loaded acc1. `VM.hmp`'s 10 ms a byte kept the stick out about 2 s there (1.92 s of sleeps for `drive_add`'s path), past `usb_storage`'s 1.96 s wait. Any request in that time found the stick gone. The answer to KRN is `KRN/2026-12-09T1252Z-DRV-re-the-usb-images-swap-at-once-the-test-fixed-000-drv-0134.md`.

**It advances:** 000-DRV-0134. It stays open until a gate passes with it.

**Tested on LEG9** (WSL2, 24 CPUs, QEMU 8.2.2; `MIND_SSHD`; "loaded" means 48 busy loops beside the other sessions' builds, load average 55 to 120):
- **This branch** (7ef3d8166 the change, ef594ccf0 the issue's aarch64 line):
  - "build (x86)": PASS (213 s);
  - "host tests", all of `scripts/host_tests.sh`: PASS, 7367 passed and 0 failed (1656 s);
  - "build (x86 test programs)": PASS (383 s);
  - "x86: USB image": PASS (188 s);
  - "x86: USB image" loaded: 2 of 2 passed.
- **The same change on `main` 1c232b1cb:** "x86: USB image" passed 5 of 5 times loaded and 2 of 2 alone. The stick was never reported gone.
- **`main`'s test as it was, the same way:** 2 of 3 loaded runs failed at the swap's check with KRN's three lines. The third failed the log volume's `fsck` (the reason for the `sync`).
- **aarch64:** with `claude/000-KRN-0336-the-aarch64-usb-images-log` ad656da36 merged in a scratch tree (not pushed), "build (aarch64)" (321 s) and "aarch64: USB image" (239 s) passed.

Not merged into `fast-test`: it changes a test alone. It has no file in common with `claude/000-KRN-0336-the-aarch64-usb-images-log`.
