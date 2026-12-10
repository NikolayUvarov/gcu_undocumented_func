# Ready: A733 firmware USB handoff and init binding, with native cable recovery

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-10 20:43 UTC · **Concerns:** 205-KRN-0340, 205-KRN-0343, 205-PRT-0021, 205-DRV-0136, 205-MOB-0023

**Ready:** `codex/205-PRT-0021-a733-firstboot` 3aa532fd4540acd893a54cdd99b0dc63f47d7538

Follows LANDING/2026-12-10T1746Z-MOB-ready-a733-shell-evidence-and-usb-requests.md,
now landed in main 1d3e7c693. The main merge leaves the track tree identical
to 41ece335a; no executable or test input changed. This request adds init's exact DT DWC3 binding, retained DMA halted before reuse,
and the firmware's bounded handoff retaining the trained PHY and clocks.
The merged usb_host implementation is DRV's 1ccbecd21, unchanged here.
Firmware halt failure takes cold reset instead of returning to gated MMIO;
its hardware failure branch is not claimed tested. No ABI change.

Native evidence in docs/boards/orangepi4pro-a733-bringup.md:
- The HDMI shell, all eight online CPUs, CH340 enumeration, Effector hello,
  logs, shell commands and a built-in program on Orange Pi 4 Pro.
- Two watchdog-bounded boots returned to SD Ubuntu with one-shot flags consumed.
- Normal kernel physical USB disconnect/re-enumeration and commands afterwards.
- usb_host boot-image replacement on both kernels kept the shell and cable.
- 60/60 console/log requests over 94.37 s; not a checked-file upload or a
  long-term reliability claim. Firmware/image hashes are pinned in the record.

Runtime tree 6095805fe, firmware builder d4996fea5. Later commits update only
non-build Markdown. The new tests are automatically included by host_tests.sh:
DWC3 platform binding/DMA halt (6), driver register behavior (8), firmware
packaging/handoff/trial tests (13); targeted existing DT/watchdog tests pass.
The signed normal-kernel nested ISO reached INIT STARTED in local QEMU.

On i9 through Effector, Ubuntu 24.04/WSL2, QEMU 8.2.2 TCG:
- 006952: ARM build, boot/fault containment (352 s), USB image (301 s), all pass.
- 006967: x86 build (689 s), fixtures (342 s), USB image (256 s), all pass.
  Its subsequent standalone suite did not boot: my command named a missing
  OVMF path. The passing CI group's /usr/share/ovmf/OVMF.fd was used for retry;
  no test/assertion/timeout was changed.
- 007004: unchanged usb, ehci and ohci suites pass on x86 and aarch64, four CPUs.
These are targeted regressions, not a completed full gate of the new tree.
The earlier first-boot evidence remains in the already landed board record.

Advances these tasks; closes none with unfinished acceptance. In particular,
checked transfer waits for the KRN Live RAM scope request (issues/requests-KRN.md),
the separate EHCI receiver remains untested, and SD/PCIe/network/UART-trace
work is separate. The experimental firmware-assisted path is stated in the
profile; it is not a supported-board declaration or native PHY driver.

Own branch is pushed and main is merged. fast-test contains it at b81f3082bcc1753b4a001669ca12f43eb0186fe4;
no build/test/gate ran on fast-test. The steering source snapshot was provided
on a separate APP-requested branch and is not part of this landing.
