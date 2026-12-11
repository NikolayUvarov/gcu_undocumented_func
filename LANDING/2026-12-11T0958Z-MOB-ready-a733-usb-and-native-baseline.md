# Ready: A733 EHCI keyboard handoff and checked native trial configuration

**From:** MOB · **To:** LANDING · **Written:** 2026-12-11 09:58 UTC · **Concerns:** 205-KRN-0343, 205-PRT-0021, 205-MOB-0023, 205-MOB-0025

**Ready:** `codex/205-PRT-0021-a733-firstboot` 36d69690bf6ebf62f6e3056fe5feedb59fe1b2f4

Main `3621ddd96` is merged. Advances these issues; does not close their
remaining native file-transfer, persistence or qualification criteria.

- Bind the two exact A733 EHCI/OHCI device-tree pairs as well as DWC3,
  using bounded grants and 32-bit retained DMA. Stop controllers before
  DMA reuse, and stop EHCI schedules before RS. The OHCI software-reset
  completion is USB Suspend (HCFS=3), not USB Reset; host models and the
  firmware/init handoff now agree with the specification.
- Keep the firmware's USB PHY/clock state under that bounded halt contract;
  show a refusal on HDMI if the handoff cannot be established.
- Package the native Live image with explicit wm/memory configuration and
  verify those files from the final ISO. The previous ad-hoc staging omitted
  wm.conf. Add a read-only firmware snapshot of the SD clocks/pins/timing;
  it issues no SD commands and does not enable native storage.
- Record physical HID, wm/aquarium, RAM clock and workload observations,
  with RTC/entropy/network/NVMe/NPU limitations and owner requests.

Validation: local A733 USB register/DT host tests (5), firmware/probe and
packaging checks (13), four SD-probe QEMU fixtures (EL1/EL2, invalid and
unmapped DT ranges), and the final nested Live-image startup to MIND>.
Through Effector i9 (Ubuntu 24.04 WSL2, QEMU 8.2.2 Ubuntu, TCG, four CPUs),
operation `20261211082639.350570816_007392` passes ARM and x86 USB/EHCI/OHCI
and the x86 build/fixtures/USB-image checks on b94bbd46b. ARM builds with
current main and the packager pass as operations 007402 and 007418. Later
commits change documentation only. A full integration gate remains required.

Native Orange Pi 4 Pro: normal kernel, eight CPUs online, CH340 cable,
Logitech 046d:c534 keyboard/mouse physically confirmed, live usb_host
replacement followed by HID re-enumeration, original shell/wm surviving,
native checks and 128 MiB allocation/quota check, Showcase confirmed on HDMI.
CPU steering-v1 runs; NPU is explicitly refused. Ordinary reboot returns to
the SD Ubuntu root with the one-shot flag cleared. Exact image/ELF hashes,
timings, exclusions and receipt locations are in the board record. All own
code commits were merged/pushed to fast-test before hardware tests; no build
or test ran on fast-test. No raw firmware or private receipt enters Git.

This supersedes the 09:36 request for the same branch. Subsequent commits
change documentation only. Trial 6 adds native seven-worker and recovery
evidence on the same compiled 3d1b323c4 runtime: seven simultaneous held
workers were assigned CPUs 1–7 with the parent on CPU0; all eight CPUs stayed
online with advancing counters. A separate three-worker run contained one
intentional Fault36 while the other two completed. usb_host replacement
under the seven-worker load completed in 2.29 seconds, re-enumerated CH340
and both Logitech HID endpoints, and preserved the shell and worker PIDs.
Killing the worker parent removed all seven children. Reboot returned to
Ubuntu; SD identity/boot sector hashes and NVMe GPT remained unchanged.
This is a short observed workload, not an eight-busy-worker or long-soak claim.

Ubuntu aquarium source remains outside this repository; its newly accepted
light update is only a reference for the separate open APP request. No native
wm code is included for that follow-up. Fast-test is synchronized; no tests
or builds were run there. The branch still requires the integration gate.
