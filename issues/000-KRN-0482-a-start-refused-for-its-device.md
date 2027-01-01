# 000-KRN-0482 — `svc start` says "it runs already" of a service whose device did not stop; and three checks and tools of the test machines

**Type:** init, `svc`, shell, tests · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-12.3

**Asked by:** DRV, 2026-12-31 (`KRN/2026-12-31T1233Z-DRV-0476-0477-on-the-board.md`, items 1, 2 and 4). Item 4 below was seen in a trial run of the same day.

## Problem

1. **A wrong answer.** `init`'s `run` stops the service's device before a start. When that fails, it passed on `quiesce`'s `ERR_BUSY`, which to `svc` and the shell means that the service runs. So the operator read "it runs already" of a service that does not run, and whose device is the trouble.
2. **No redirected USB device.** The QEMU 8.2.2 that `scripts/setup_build_env.sh` builds on Ubuntu 22.04 has no `usb-redir`. The checks with a USB device of our own fall back to the system's QEMU there.
3. **A check that a loaded machine fails.** `dmesg_check` logs a forged line and reads the last three records. The kernel's lines of the minute came in between once.
4. **Two counts taken apart.** `monitors_check` compares the capabilities that `top` lists for `init` with `stat`'s count a little later. On acc-2 they were 98 and 97 once (aarch64, da37036282f0). The same tree passed there an hour later. `init` most likely held one for a moment, as it does for the reply to a call it answers. Which one it was is not known.

## Plan

1. `run` answers `ERR_IO` when the device did not stop. `svc start` and the shell's `run` say so and point at `init`'s log. No code is new; `ERR_IO`'s comment names the use.
2. The script installs `libusbredirparser-dev`, builds with `--enable-usb-redir`, and builds again where the QEMU that is there lacks it.
3. The check logs its line and reads again, three times at most. The line has to be among the last three records once.
4. Where the two counts differ, both are taken once more.

## Acceptance criteria

- [x] `svc start` of a service that runs still says so, and `run` of it too, on both architectures. x86-64: "x86: services, storage, audio" passed on acc-1, 2026-12-31, at 26615a7a48, a trial tree of `main` with that day's landing requests and this change at 9b7a21c516. aarch64 cannot run `services`: the suite expects the PS/2 keyboard's service and stops there (x32-128, 50786aadef, 2027-01-01). So the two answers are checked at the end of `shell` as well, which both architectures have: "aarch64: programs, shell and four CPUs" and "x86: keys, shell, tools" passed with that on x32-128 (16bc576146, 2027-01-01).
- [x] The second count in `monitors_check`: the first count was made wrong by hand, and the check went on after its second one (QEMU, x86-64, this session's container, 2026-12-31).
- [ ] A device that does not stop: seen on a board, or in a test that can make one. QEMU's devices all stop.
- [ ] The script's new QEMU on the machines with Ubuntu 22.04 (acc-1, acc-2, x32-128), which the maintainer runs as root.

## Progress — 2026-12-31

- **The log's check, tried whole.** On `un-i7-930` the block store's line of the minute came after the forged one, not between, and `dmesg_check` failed: only the first half of its condition was in its three tries. All of it is now. With a stand-in for the machine two such answers are passed over and a third fails; the `services` suite passes (x86-64, 1 CPU, this session's container). "x86: one CPU" passed with it on x32-128 (0308d91da3) and "x86: services, storage, audio" on acc-1 (c8b45eb50b), trial trees of 2027-01-01.

## Related

[000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md) (the gate's machines), 205-KRN-0477 (where it was seen).

## Progress

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: `services` on aarch64, a device that does not stop, and the new QEMU on the three machines.
