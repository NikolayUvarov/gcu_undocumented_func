# 000-KRN-0482 — `svc start` says "it runs already" of a service whose device did not stop; and two things of the test machines

**Type:** init, `svc`, shell, tests · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-12.3

**Asked by:** DRV, 2026-12-31 (`KRN/2026-12-31T1233Z-DRV-0476-0477-on-the-board.md`, items 1, 2 and 4).

## Problem

1. **A wrong answer.** `init`'s `run` stops the service's device before a start. When that fails, it passed on `quiesce`'s `ERR_BUSY`, which to `svc` and the shell means that the service runs. So the operator read "it runs already" of a service that does not run, and whose device is the trouble.
2. **No redirected USB device.** The QEMU 8.2.2 that `scripts/setup_build_env.sh` builds on Ubuntu 22.04 has no `usb-redir`. The checks with a USB device of our own fall back to the system's QEMU there.
3. **A check that a loaded machine fails.** `dmesg_check` logs a forged line and reads the last three records. The kernel's lines of the minute came in between once.

## Plan

1. `run` answers `ERR_IO` when the device did not stop. `svc start` and the shell's `run` say so and point at `init`'s log. No code is new; `ERR_IO`'s comment names the use.
2. The script installs `libusbredirparser-dev`, builds with `--enable-usb-redir`, and builds again where the QEMU that is there lacks it.
3. The check logs its line and reads again, three times at most. The line has to be among the last three records once.

## Acceptance criteria

- [ ] `svc start` of a service that runs still says so, and `run rtc &` too (`services`, x86-64 and aarch64).
- [ ] A device that does not stop: seen on a board, or in a test that can make one. QEMU's devices all stop.
- [ ] The script's new QEMU on the machines with Ubuntu 22.04 (acc-1, acc-2, x32-128), which the maintainer runs as root.

## Related

[000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md) (the gate's machines), 205-KRN-0477 (where it was seen).
