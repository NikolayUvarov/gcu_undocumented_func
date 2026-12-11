# Ready: A733 EHCI keyboard handoff and checked native trial configuration

**From:** MOB · **To:** LANDING · **Written:** 2026-12-11 09:36 UTC · **Concerns:** 205-KRN-0343, 205-PRT-0021, 205-MOB-0023, 205-MOB-0025

**Ready:** `codex/205-PRT-0021-a733-firstboot` a57e04e02b4009e692bff6017d57e21b641904ac

Main `2b1c75593` is merged. Advances these issues; does not close their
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
