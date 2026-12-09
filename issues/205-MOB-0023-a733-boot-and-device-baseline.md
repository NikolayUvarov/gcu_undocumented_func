# 205-MOB-0023 — Orange Pi 4 Pro: boot contract and device baseline

**Type:** board bring-up and firmware integration · **Owner:** MOB / Codex (maintainer's Orange Pi work) · **Priority:** P1 · **Status:** in progress (2026-12-09: Ubuntu evidence collected, MIND not booted) · **Blocked by:** [PRT boot contract](requests-PRT.md#a733-boot-contract-2026-12-09), [KRN platform resources](requests-KRN.md#a733-platform-resources-2026-12-09) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer wants MIND on the Orange Pi 4 Pro (A733, 4 GiB), including its NPU and peripherals. The existing board images target H5/H618. The A733 vendor boot package overlaps their disk layout, its U-Boot disables UEFI loading, and its DT/resource bindings differ. A working Ubuntu installation is now available on a validated replacement microSD; the HUADISK NVMe still has no enumerated endpoint.

## Plan

1. Preserve a private hardware evidence bundle and publish a sanitized audit with exact software versions and evidence limits.
2. With PRT, establish firmware provenance, DRAM/secure-world reservations, a UEFI handoff or explicit loader alternative, and a non-overlapping SD layout. Obtain an early UART log before calling the image bootable. Do not change SPI to obtain the first boot.
3. With KRN, validate the live DT bindings, interrupt hierarchy, clocks, UART, memory above 4 GiB, PSCI and eight-CPU topology. Request changes in owned areas before editing them.
4. Split native SD, GMAC/PHY, USB/HDMI, AIC Wi-Fi/Bluetooth, ES8389 audio, HYM8563 RTC, GPIO/I2C/SPI/PWM, power/thermal, video/GPU and optional camera/display work into owned tasks using the audit's inventory. Record unpopulated and untested devices explicitly. NPU feasibility has its own task below.
5. First operational milestone: shell, microSD and wired Effector, followed by an update and recovery run. Add the board catalog/profile only with the firmware and hardware evidence they describe. Return to SSD/dual boot after PCIe enumerates a usable endpoint.

## Acceptance criteria

- [x] Linux and firmware configuration, running DT, device bindings and NPU baseline captured with dates and hashes; [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md) distinguishes observations from plans.
- [ ] Firmware inputs and license/source dependencies pinned; early UART trace and memory reservations recorded; image regions checked for overlap.
- [ ] MIND boots the A733 from SD to the shell, with timer/interrupts, all eight CPUs and storage read/write/flush validated on this configuration.
- [ ] Ethernet survives sustained traffic while Effector remains responsive; an update and its recovery path are demonstrated on this board.
- [ ] Every inventory row has a tested support statement or a named remaining task/limitation; no inherited H5/H618 claim. Tests and the board profile are updated with exact build/firmware IDs.

## Related

- [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), A733 NPU feasibility and native integration prerequisites.
- [205](205-aarch64-boards.md), real aarch64 boards; [178](178-models-on-every-accelerator.md), ARM accelerators.
- Assignment: `ALL/2026-12-09T1003Z-DRV-MOB-who-works-on-what-the-orange-pi-port-with-codex.md` on `internal-dev-messages`; user request of 2026-12-09 for this board.
