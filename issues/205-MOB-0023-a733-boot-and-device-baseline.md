# 205-MOB-0023 — Orange Pi 4 Pro: boot contract and device baseline

**Type:** board bring-up and firmware integration · **Owner:** MOB / Codex (maintainer's Orange Pi work) · **Priority:** P1 · **Status:** in progress (2026-12-13, trial 15 at 8d633f634 verified the annual Effector grant, health and ring, Ubuntu returned but the reboot result timed out, NVMe ownership pending) · **Blocked by:** [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md), [physical boot trace](../issues-human/README.md#21-orange-pi-4-pro-early-boot-observation), [PRT handoff review](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md), [peripheral requests](requests-DRV.md#a733-peripheral-work-after-first-boot-mob-2026-12-13), [SDIO grants](requests-KRN.md#a733-sdio-in-init-for-drv-0141-mob-2026-12-13), [EHCI serial](requests-DRV.md#ch340-on-ehci-pipes-and-polled-bulk-in-are-missing-mob-2026-12-12), [native SD](205-MOB-0025-a733-mmc-v5p3x.md), [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md), [205-DRV-0143](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md), [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md), [native PCIe host](205-PRT-0023-a733s-pcie-host-after-the-firmware.md), [stale STOP after reboot](requests-LNK.md#finish-a-missing-run-after-reboot-mob-2026-12-13), [Link responsiveness](requests-LNK.md#keep-the-link-responsive-during-a-shell-call-mob-2026-12-12), [reboot acknowledgement](requests-EFF.md#live-reboot-result-after-a-ring-transfer-mob-2026-12-13), [update result after reboot](requests-EFF.md#keep-update-admission-time-across-staging-and-reboot-mob-2026-12-13), [351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md), [softer aquarium light](requests-APP.md#softer-pools-on-the-aquarium-floor-mob-2026-12-13), [APP fish spacing](requests-APP.md#aquarium-spacing-during-close-passes-mob-2026-12-13), [fish lens and surface](requests-APP.md#first-person-optics-and-the-water-surface-mob-2026-12-13) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer wants MIND on the Orange Pi 4 Pro (A733, 4 GiB), including its NPU and peripherals. The existing board images target H5/H618. The A733 vendor boot package overlaps their disk layout, its U-Boot disables UEFI loading, and its DT/resource bindings differ. A working Ubuntu installation is available on a validated replacement microSD. A bounded Gen1 link retry makes the HUADISK NVMe usable. Ubuntu's SD-loader/NVMe-root trial and return to SD are verified; MIND boots from an NVMe image through firmware into RAM. The kernel can identify the NVMe endpoint. Native block access and SD-less boot remain unverified.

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

## Progress (2026-12-09): first-boot evidence narrowed

The [audit follow-up](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md#follow-up-sufficient-data-to-begin-the-first-boot-2026-12-09) pins actual SD boot bytes, extracts EL1/PSCI/GICR/timer evidence, and identifies the UART register interface in the vendor reference. The timer directly names the GIC; wakeupgen handling is needed for peripheral SPIs. No further broad inventory blocks starting firmware and early-UART work. The physical UART connector/voltage and power-on log, reproducible EFI-capable firmware and its actual memory handoff remain missing. MMC behavior is needed for the subsequent native-storage milestone.

Ubuntu HDMI recovered at 3440x1440/60 after the maintainer requested a reboot following monitor exchange. This is recovery evidence, not a hotplug fix. Add monitor replacement/reconnection to the eventual board display tasks.

Implementation starts with [`tools/a733_firmware`](../tools/a733_firmware/README.md):
a pinned EDK2/platform build and checked uImage packaging, without deployment or
a supported-board declaration. PRT/KRN numbered the work as PRT-0021 and
KRN-0340 and explicitly delegated it to Codex on its own branch in
`MOB/2026-12-09T1801Z-KRN-PRT-a733-tasks-numbered-codex-may-make-them.md`.
Their review and the landing queue remain required. The candidate uses RAM-only
UEFI variables and excludes the upstream SPI FVB/FTW drivers.
The NVMe follow-up in the audit records two automatic Ubuntu recoveries and
read-only transfers; no SSD partitioning or native storage claim follows.

## Related

- [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), A733 NPU feasibility and native integration prerequisites.
- [205](205-aarch64-boards.md), real aarch64 boards; [178](178-models-on-every-accelerator.md), ARM accelerators.
- Assignment: `ALL/2026-12-09T1003Z-DRV-MOB-who-works-on-what-the-orange-pi-port-with-codex.md` on `internal-dev-messages`; user request of 2026-12-09 for this board.

## Bench update — 2026-12-10

The [bring-up record](../docs/boards/orangepi4pro-a733-bringup.md) separates
Linux inventory, the tested Ubuntu NVMe-root boot and SD return, the native
EFI probe, and MIND's persisted loader HANDOVER. The HDMI-retaining firmware
revision was also tested on the board; neither a kernel screen nor a UART
trace has been observed. A reserved-RAM screenshot recovery failed its
sentinel-retention control and is not kernel evidence. Ubuntu is the default,
with its aquarium services restored; the diagnostic overlay is disabled.

KRN-0340's implementation and firmware changes are on their own branches and
in fast-test. The build and targeted checks also pass after merging main's
round 217. At 17:05 UTC, 43 of 47 standard QEMU groups have captured successful
exits and four have complete passing transcripts from later-timed-out aggregate
operations; none remains pending. ARM previous-release, link-update and
network/TLS/Effector checks passed. The last used a synchronously waited session
without a controlling terminal after a host process-group stop; test source,
assertions and timeout were unchanged. Initial failures are retained as evidence.
There is no full green gate or native MIND support claim. The physical observation
needed next is recorded in [issues-human](../issues-human/README.md#21-orange-pi-4-pro-early-boot-observation).

The loader's AArch64 ELF instruction visibility and the EL1 page-table
transition are now explicit [PRT review requests](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md).
Native boot completion also waits for that review; these are source-level
questions, not diagnosed causes of the board's stop. No change to the generic
loader or MMU is included in MOB's delegated DT/watchdog implementation.

## Native device work queued — 2026-12-10

[205-MOB-0025](205-MOB-0025-a733-mmc-v5p3x.md) owns A733 SD v5p3x
qualification; KRN's binding is requested separately. DRV has the concrete
GMAC request above, and PRT the native PCIe-host request. Their owners number
their work; no existing H5/H618 or firmware NVMe result is carried over.
This separates first kernel entry, persistent storage and the Ethernet path
needed for native Effector. Wi-Fi/SDIO, Bluetooth and the remaining peripherals
retain the explicit untested limitations in the inventory and are not implied
by a working wired path.

## Attended trial — 2026-12-10 17:32 UTC

The maintainer observed `MIND>` on HDMI with the existing cd18692b5 kernel and
HDMI-retaining firmware. Kernel and shell execution are now observed; the
UART trace, keyboard input, CPU count and native storage/peripherals are not.
The confirmed-slot `watchdog-test` image intentionally resets after its CPU
stop, and Ubuntu recovered with the trial disarmed. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc)
pins the artifacts and private receipts. Earlier unobserved attempts are not
classified as failed boots. PRT's generic handoff review remains a review,
not an explanation of a demonstrated A733 failure.

The newly connected CH340 receives effector485 traffic in Ubuntu. Native
DWC3/xHCI resources, clocks/PHY and USB enumeration are separate dependencies,
recorded for KRN and DRV; neither that receive-only check nor the shell prompt
closes the wired-control acceptance criterion.

The follow-up Linux `mindlink serve` check completed a 256 KiB transfer in
each direction with byte equality and matching SHA-256. The temporary slave
was stopped and the cable lease released. This establishes one working
physical bidirectional exchange on Ubuntu, not a native MIND USB result.


## Native USB evidence — 2026-12-10

The [board record](../docs/boards/orangepi4pro-a733-bringup.md#native-usb-console-and-eight-cpus--2026-12-10-20022013-utc)
pins the 6095805fe OS image and d4996fea5 firmware. Two watchdog-bounded runs
enumerated the CH340 and answered hello/log. The second also ran cpus/ps,
reported all eight CPUs online, and recovered the cable and shell after
usb_host was replaced with its boot image (PID 5 to 35). The shell stayed
PID 32. The readonly Live volume blocks checked uploads; the separate EHCI
receiver and physical unplug/replug remain open. Both trials returned to SD
Ubuntu. The complete UART trace and firmware halt-failure injection remain
unobserved. Combined ARM build/boot/USB QEMU checks passed; x86 regressions
are running. No acceptance criterion with unfinished parts is closed.


## Maintainer's six native milestones — 2026-12-11

The next run starts with KRN-0343's EHCI keyboard fix, then `check`
(kernel/security/clock/services), `kbench` (memory/timer/workers), and wm's
native aquarium. CPU-online and idle uptime remain separate from load and
fault-containment evidence. UART capture still requires the physical debug
connection; USB cable logs are not early UART logs.

MOB continues microSD qualification (MOB-0025 / KRN-0344) and native PCIe
(PRT-0023). Only a bounded disposable MIND range may be written; Ubuntu and
its boot package stay outside storage tests. Persistent dual boot, slots and
rollback require native storage verification first. LNK's RAM transfer and
KRN-0346 only unblock temporary uploads and do not satisfy persistence.

Owned-track dependencies: [DRV](requests-DRV.md) for GMAC, AIC SDIO Wi-Fi,
native HDMI and the NPU driver/runtime boundary; [BLT](requests-BLT.md) for
AIC UART transport; KRN-0341 for NPU DMA/IRQ resources; APP's existing
0171–0174 for wm's aquarium and independent intelligence/backend/rate/budget
settings. These requests were explicitly renewed through Git. NPU execution
on Ubuntu is not evidence of a native MIND driver, DMA isolation or runtime.


### Baseline after the EHCI fix — 2026-12-11

The [board record](../docs/boards/orangepi4pro-a733-bringup.md#ehci-receiver-and-normal-kernel-baseline--2026-12-11)
records 22 passing native checks, two missing-RTC failures, two skips, and
the unmeasured workers group. All eight CPUs are online. wm starts and
survives usb_host replacement; actual HDMI/input confirmation is pending.
No boot RNG seed is available. The existing entropy task KRN-0279 and the
RTC driver request must be completed before their functionality is claimed.
Native persistent storage/network/NPU are still separate unfinished steps.

### Showcase on the native board — 2026-12-11

The maintainer confirms transitions on HDMI with runtime `3d1b323c4c07`:
anemone, travel and fish-eye. Two 60-second samples show 1180/1184 frames
at target 20 FPS, mean background draw 28 ms and zero simulation time
dropped. A 128 MiB memtest allocation kept its contents, refused an allocation
beyond its quota and freed the allocation; kbench workers reports two
measurements, zero failures. This is not yet an eight-way load test.

The maintainer reported unnatural light during third-person travel and
natural light in fish-eye. APP's [water and sand switches](../issues-done/000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.done)
and [light correction](000-APP-0176-the-aquarium-light-with-a-moving-camera.md)
are in main at 7c0222a24 and f5a2a27bf respectively. The full A733
check across camera modes remains open.


### Native worker and recovery checks — 2026-12-11

Trial 6 with the same runtime and an explicit memtest memory allowance
completed seven counters, each 200,000 increments. A deliberate fault in
one of three workers left the other two running to completion. A held
parent and seven workers were placed on CPUs 0–7; under roughly one minute
of seven-worker load, USB was replaced and CH340/Logitech re-enumerated
while the workers and original shell survived. Killing the parent removed
all seven workers. Ubuntu returned with its root, GPT and checked SD
sectors unchanged. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#seven-workers-fault-containment-and-usb-under-load--2026-12-11)
pins the configuration and evidence. This is not yet a long soak, native
persistent storage, networking or NPU execution.

### Native network, display and SD checkpoint — 2026-12-12

205-DRV-0142 now records the maintainer's confirmation of correct 3440x1440
HDMI output. 205-MOB-0025 records six native read-only SD probes matching
Linux. 205-DRV-0140 records native DHCP, 600/600 incoming MTU-sized echoes,
10/10 outgoing echoes, DNS and verified TLS 1.3, after the missing YT8531
125 MHz clock configuration. Its exact component IDs are in that issue.

The xHCI Effector485 path and native GMAC replacement work. EHCI serial
polling/pipe creation is still requested from DRV; normal network Effector
needs writable private state on this read-only Live boot. These are remaining
constraints, not failures of the now-qualified basic Ethernet data path.

### Checked Live transfer on DWC3 and the separate EHCI path — 2026-12-12

For the installed ISO 88d375da45913f8d093773a500954cb8ff9393ea5704e5659da6b79f430e4045
and the firmware, kernel and init of [the repeat boot](205-DRV-0140-the-a733s-gmac-for-native-effector.md#persisted-image-and-repeat-boot--2026-12-12-0017-utc),
usb_host SHA-256 acec8988b4957d0421dedfdb883deb02e58795a63450abe4f95debc224738717,
operation 12298 records ram:link/ on Live and the DWC3 cable at 460800 bit/s.
HELLO (12333) explicitly said "files in memory, gone at the next boot".

Effector485 put/stat/get operations 12326/12327/12328 returned all 101400 bytes
of the AArch64 uptime program built on 8b399e615. The original and readback
match byte for byte, SHA-256
74a0ac93dbe4d821dee2853048f869a6500ac4c4c7223d2981d748f11b350a72.
Run 12329 started PID 149, reported 37 tasks and exited 0. Log 12330 records
the path. Operations 12336/12345 then replaced a733_gmac from RAM and restored
its boot copy. This is volatile developer mode. It grants no evidence of
persistent updates or normal network-agent enrollment. The image includes
965467b7f and 0e82bf656. The later [LNK-0058 repeat](205-LNK-0058-link-files-on-a-live-boot.md#progress)
on fc21ab225 after round 228 passed (12695–12700, xHCI).

Both EHCIs reported CAPLENGTH 10, HCIVERSION 0100, HCSPARAMS 00001101 and
HCCPARAMS 0000A026 in 4096-byte windows (12298). EHCI1 saw hub 1A40:0101
at high speed, address 1, and Logitech 046D:C534 at full speed, address 2,
via the translator on hub port 3. HID claimed interface 0 EP81 and interface 1
EP82. A camera and a new first keyboard report are still needed on this exact
configuration for DRV-0138. The earlier input run used a different binary.
The separate [CH340 request](requests-DRV.md#ch340-on-ehci-pipes-and-polled-bulk-in-are-missing-mob-2026-12-12)
has a review patch for DRV and a passing 16-case controller model. The patch
has not run on the board.

### 2026-12-12 — link-console while wm owns the screen

On the same native Live boot, scripts reading the two desktop settings through
the CH340 timed out at 60 s each (12408, 12410). The host briefly reported
the board offline. A concurrent Ethernet check had four replies out of four.
After Ctrl+Z, the shell logged a late reply to a caller that had given up.
The same two scripts returned in 235 and 215 ms (12415, 12416). Both files
matched the boot inputs byte for byte after excluding the terminal newline.
Restoring the recorded foreground PID brought back the same wm (37) and shell
(34). Neither the board nor the Link was restarted. Do not blindly resubmit a
timed-out operation. The APP and LNK requests above cover this case separately
from the missing EHCI bulk path.

### Installed Ethernet and USB checkpoint — 2026-12-12

The tested code is on `codex/205-MOB-0023-a733-qualification` at fc21ab225,
merged into fast-test as 53d2bfdef. It reached main in cb73db692. The [loaded transfers](205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure)
record the normal fc21ab225 installation on NVMe, including the remaining
latency under load. Boot log 12626 has 3440x1440, the CH340 on xHCI,
and both EHCI windows reporting the expected capability registers. EHCI1
again has 1A40:0101 and the split for 046D:C534 at address 2 via port 3.
EP81 and EP82 are polled. This build of usb_host has SHA-256
5310c6fd22d3c2e6ab2b490dddd71c8ab9a2f18c8fceabf7e8cdd806edcb6def.
No matching 046D:082C camera or first 8-byte keyboard report was seen
in this capture. The Link reported one damaged frame at startup. In the
first four minutes usb_host reported 159, 63, 17 and 53 deferred bulk
transfers, all answered, longest 6 ms. HELLO 12694 confirmed a Live link.
These are xHCI serial results. The [EHCI proposal](requests-DRV.md#ch340-on-ehci-pipes-and-polled-bulk-in-are-missing-mob-2026-12-12)
is still under review, with no native CH340-through-hub result.

### Follow-up on the installed board — 2026-12-12

- [205-NET-0120](../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done) records the volatile netstack replacement over the checked xHCI CH340 cable. On fc21ab225 with dc6b55e03 the worst loaded RTT across three 16 MiB transfers each way was 13.9 ms. One missing echo before load and a separate unexplained idle spike are recorded there. The improved stack is in RAM until reboot. The default boot remains Ubuntu.
- The earlier cable-only image did not exercise the network agent. See trial 8 below for the joint EFF run.
- [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md) tracks Ethernet identity and PHY after power loss. The current evidence is from warm starts only.
- A new link-only Live candidate was packaged locally from the 58a400e2d binaries with 7686737c7 tools (test-only difference). SHA-256 `07f3b9c0d81ee174633e3f35335dc0012c9436f720f20070a492f41b9d037841`, 96 MiB. Slot A readback matched init, vfs_server, netbench and the exact tested netstack. The configuration hashes match trial 6. The ISO reached wm and the aquarium under QEMU virt with ramfb. No installation or hardware result is claimed for that ISO.

### Native Live agent on the A733

2026-12-12, trial 8. Warm SD to NVMe one-shot boot, slot A in a
read-only RAM volume. Ubuntu remains the default. The joint test branch
`codex/205-MOB-0023-a733-live-check` at efc9e9103 includes the MOB code
from cc5f0647e, the EFF service changes and the ISO check from 58a0f6cb1.
The branch reached fast-test in 3be25941a. This is a hardware result on
the joint image, independent of the landing of either branch.

| Input | SHA-256 |
|---|---|
| UEFI uImage | `856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7` |
| NVMe EFI launcher | `585a56e49531f839ca790a8bc900911f85c2db7395f04e6977954cf5a697c46d` |
| BOARD.DTB | `360316301b5aa7749677b4edac87964a10f3be99841f6b13df749cc34a30de40` |
| 96 MiB ISO before local seed provisioning | `48664d6e16c481e4699eb5fe096c6f4e789be8be00bea19e8dab0a6073284230` |
| kernel | `2922e925b698e9e790b570ae455f2b444af118b085438b6aa6b577f7fb056281` |
| init | `04594adbfb353f9e525ccd917f12d4fd9a308e0fb0d61fa1978f9a08ffae1c68` |
| usb_host | `5fd160f415fe5b828ef825a592187e1c5842fad4ce019a03d921389e4d061e84` |
| a733_gmac | `06378772d28defe30227e917374a41078d38deedeafd29b0ede8c730797b654e` |
| netstack | `7ff442865aee4bc44c6dae53fbdd3a897a84250114606568fcf3efe425a8cc2e` |
| effector | `44c9943960ccd066d37241eb6e47bd797796a4e35803707a1a5f7a10a6628f2e` |
| effector_gw | `a5034945169905700ba075dd86dba8265b474d1c1f79a79f5fa3a6a527d27dbe` |

The prepared partition and boot files were read back before selecting
the one-shot boot. Operation 12731 shows the monitor's 3440x1440 mode,
CH340 on DWC3/xHCI, both EHCI and OHCI pairs and the EHCI1 hubs
1A40:0101 and 2109:2817 with 0BDA:8152 and 046D:082C. No C534 in
this capture. The Link reported one damaged frame at startup, then
137/137 deferred bulk operations answered in the first minute (max 6 ms).
The UTC source was the operator host via CH340 (12730) at 7.057 s.

[The private directories and heartbeat](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done#joint-live-check)
and [the loaded and restart measurements](205-DRV-0140-the-a733s-gmac-for-native-effector.md#live-agent-under-load)
use this same boot. The agent awaits activation and has remote operations
off. No persistent state, unattended UTC, remote update, rollback, cold
boot or native NVMe driver is qualified by this trial.

### APP delivery, 2026-12-13

The requested [light pools](../issues-done/000-APP-0179-light-where-a-beam-reaches-the-sand.done), [workload controls](../issues-done/000-APP-0180-the-aquariums-workload-controls.done), [palettes](../issues-done/000-APP-0181-bright-and-soft-aquarium-palettes.done) and [script wait fix](../issues-done/205-APP-0182-a-script-waits-only-for-what-it-started.done) are on main at e1dca7872. The Link responsiveness request remains separate.

### Native trial 9 on the Orange Pi 4 Pro, 2026-12-13

Warm one-shot from SD to NVMe on the same UEFI, launcher and BOARD.DTB as
trial 8. Ubuntu remains the default. The boot log identifies
`codex/205-MOB-0023-orange-1213` at `e1dca78729d1`. SHA-256 of the
108 MiB ISO before local randomness was added:
`7ec2ee9193590d5c205a30a472067e83e615914a0077ba8f9820f90fb36f463f`.
The test-key manifest and 148 payloads were checked locally. On the board
the previous image was saved, all 108 MiB read back and the GPT compared
unchanged before arming. The firmware loads the volume into RAM, read-only.
The separate QEMU virt ISO suite passed on four CPUs for this source tree.

- Link 12761–12769: all eight CPUs online, timer 24 MHz, EDID preferred
  3440x1440 BGR, shell frame at 6.4 s, 4-bit SDHC identified, both EHCI/OHCI
  pairs present. CH340 on xHCI answered. This does not exercise serial on
  the detected EHCI hubs or show a native NVMe driver.
- GMAC negotiated 1000 Mbit/s full duplex at 8.037 s and used DHCP.
  With wm running, 20/20 host echoes returned (3.922/8.440/14.660 ms
  min/mean/max). Link 12770: board to local gateway 5/5 (9.409 ms mean).
  These are short samples. Neither cold start nor Wi-Fi was tested.
- No calendar device on this build. TLS reported FailedToGetCurrentTime
  at 22.269 s, UTC was set via the cable at 23.657 s and Effector reported
  server acceptance at 38.756 s. The Live endpoint was still sending
  heartbeats at eight minutes. It awaits activation and has no permission
  to run remote operations. Link 12772 and 12777 returned no fault entries.

#### Aquarium performance on trial 9

Link 12768, 12773 and 12774: wm on the EDID mode, 430x90 cells, 1720x720
background blocks of 2 px, 100% scale, Showcase, seed 2026, default bright
palette, intelligence off, 20 frames/s requested. The log covers anemone,
travel and fish-eye. The first eight complete minute counts were 650, 653,
632, 660, 607, 658, 678 and 678. This is 5216 background frames in 480 s
(10.87/s), with mean draw times of 52–60 ms per minute and a maximum of
228 ms. The simulation reported zero time dropped and 698 KiB. This is a
wm background counter, not a measurement of HDMI scanout. The earlier
two-minute sample at 3d1b323c4c07 was faster. Device load, clocks, cooling
and renderer changes have not been isolated. See [APP's open aquarium
task](000-APP-0171-a-native-ascii-aquarium-in-wm.md).

#### Trial 9 follow-up, 2026-12-13

For [205-APP-0182](../issues-done/205-APP-0182-a-script-waits-only-for-what-it-started.done),
two separate scripts sent via Link printed their respective markers once
with wm PID 38 still in the foreground (12778–12787). Both returned
within 0.5 s including host polling. No deliberately delayed reply was tried.

Three 120 s wm reef travel runs on the same 3440x1440 output targeted
20 frames/s. These are the means of the first eight 10 s samples per run
from live process logs. The final summary was unavailable after process exit.

| Fish cap / observed | Beams | Detail | Decisions | Frames/s | Mean draw ms | Peak ms |
|---|---|---|---|---:|---:|---:|
| 4 / 4 | 0 | low | off | 13.55 | 42.75 | 147 |
| 32 / 22 | 100 | high | off | 9.91 | 67 | 190 |
| 32 / 22 | 100 | high | CPU, 4 Hz | 9.88 | 67 | 195 |

6836 decisions, none deferred in the sampled CPU windows. The two high
runs were close. The low run changes three settings together and cannot
isolate their individual costs. Default Showcase was restored (12840).

The same source tree passed 25 x86 boot checks in QEMU. The Ryzen release
202612130732 booted via one-time UEFI selection, confirmed B on disk and
kept A as fallback. The mismatch between the updater and the remote
operation is recorded in [the EFF request](requests-EFF.md#keep-update-admission-time-across-staging-and-reboot-mob-2026-12-13).
This x86 result says nothing about native storage or slot updates on A733.

MacBook Pro i7-3615QM also booted 202612130732, slot A confirmed on disk
at 13.364 s with B as fallback. The x86 test-key manifest prefix was
179a6d775c28c924 on both machines (61 images checked on each). The agent
health checks counted 39 services on MacBook and 41 on Ryzen. Both remote
operations returned command_expired despite their confirmed slots.
[351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md)
has the additional MacBook block-store retention observation.

### Native trial 10 on the Orange Pi 4 Pro, 2026-12-13

Same firmware as trial 9, build `b32c8bd6d4b2`, pre-seed ISO SHA-256
`6412f3db8d00c7185eae95f8551cbeffc60258e95886a2bf3dcff578153fce5b`.
The read-only HYM8563 transport failed and TLS lacked UTC. Live
replacement isolated the ninth-clock timeout. The [RTC record](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md)
separates the boot image from the versions loaded later in memory.

With 820d54dda and trial 9's wm.conf, the ten complete intervals after
the first gave 7068 background frames in 601.1 s (11.76/s). Frame-weighted
means were 0.69 ms simulation, 27.59 scene, 20.87 expansion, 34.68 waiting
(2.22 asked), 0.97 other work. Composition and information rounded to
0.0 ms. Nine separately sampled compositor minutes gave 6345 whole
copies, zero forced, longest copy 55 ms and hold 40 ms. These windows
need not coincide. Sent the phase lines to APP for 000-APP-0188.

### Network control on A733 test images, 2026-12-13

The maintainer requires Effector on for tests. The A733 packager now
requires a pinned endpoint for ordinary trials and includes the agent-on
policy with diagnostics and reboot. Cable-only recovery is explicit.
Keep the existing one-shot and storage restrictions. Match the volatile
ID to the cable before server activation, verify a real operation and
check the return to Ubuntu. See [the test profile](../tools/a733_firmware/README.md#network-trials-205-drv-0140).

### Test network budget, 2026-12-13

The maintainer selected the long-running Effector allowance of 365 days
and 10,000,000,000 bytes per boot on this test target. The earlier hour
or 64 MiB limit could disconnect an enabled agent. Keep the single
pinned endpoint, diagnostic operations and the separate netbench budget.
Verify the grant read back from the image and repeat the connection test.

### Native trial 15 on the Orange Pi 4 Pro, 2026-12-13

[Board result](../docs/boards/orangepi4pro-a733-bringup.md#trial-15-with-the-long-running-effector-allowance).
The same activated Live endpoint received the owner-selected allowance.
Health and ring transfer passed. The server timed out on reboot and
the machine returned to SD Ubuntu. Await the EFF review before counting
reboot confirmation as reliable. Native NVMe ownership is still pending.

### Native trial 14 on the Orange Pi 4 Pro, 2026-12-13

[Repeat boot with the same agent](../docs/boards/orangepi4pro-a733-bringup.md#trial-14-with-the-same-agent-on-the-same-board).
The device-local owner file retained the activation. Health, ring,
screenshot and restart worked over Ethernet. Saved boot log unavailable.
The network grant remains bounded. Journal and audit are still in RAM.

### Native trial 13 on the Orange Pi 4 Pro, 2026-12-13

[Board result and limits](../docs/boards/orangepi4pro-a733-bringup.md#trial-13-on-the-board-and-network-return-to-ubuntu).
After owner activation the Live agent accepted network commands.
Health passed three times. Both ring logs matched the running manifest.
Network reboot returned to Ubuntu. The one-hour network grant and
per-boot ID in this image still limit unattended tests. The protected
NVMe controller remains enabled and ready after firmware handoff.

### Native trial 12 on the Orange Pi 4 Pro, 2026-12-13

[Build and checks](../docs/boards/orangepi4pro-a733-bringup.md#trial-12-build-and-host-checks)
and [hardware results](../docs/boards/orangepi4pro-a733-bringup.md#trial-12-on-the-board-and-return-to-ubuntu).
The maintainer released the board after the audit. Keep Ubuntu as the
default on every boot. Only an explicit one-shot request may select MIND.
A cable reboot returned to the SD root with the flag clear, both Ubuntu
installations retained and the aquarium and video services running.

The Live desktop and cable stayed available after the PCIe refusal.
[205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md)
and [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md)
need to settle the enabled-controller handoff before native block I/O.

### Native trial 11 on the Orange Pi 4 Pro, 2026-12-13

One-shot boot from SD via UEFI to the NVMe MIND partition, then a read-only
RAM volume. Ubuntu stays the default. The firmware inputs match the hashes
in [Native Live agent on the A733](#native-live-agent-on-the-a733).
The previous image was saved. All 109 MiB were read back and the GPT
compared unchanged. This did not exercise native MIND NVMe writes.

- Branch `codex/205-MOB-0023-a733-rtc-phases`, `2787405d717d` including
  `36c51b878` and APP `8ff7a0ba7`, merged to fast-test at `7ae4ea4a4`.
  SHA-256 before local seeding
  `a24061a6556fccb331d43301be7ff0fecd7ca4525e003037cf57e9f54fb1e6b9`.
  The test-key manifest prefix was `b3db030500bdc960`, 58 images checked
  on the board. Local packaging checked the signed volume and compared
  all 159 payloads. The branch passed 202 host tests in ten Rust groups,
  19 A733 firmware tests and the four-CPU aarch64 QEMU ISO suite.
- The [RTC](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md) reported a late
  peer at 4.266 s. R_TWI2 started at 6.363 s and the HYM8563 supplied UTC
  at 6.500 s, before Ethernet. At 6.639 s the store used the RTC. The
  shell reported 09:11:44, 09:11:45 and 09:12:22 UTC for 2026-12-13.
- Link up at 8.110 s, 1000 Mbit/s full duplex. DHCP at 18.524 s.
  At 22.731 s the Live agent reached the server and awaited activation.
  Operations were unavailable on that endpoint. A host ping series that
  included startup lost the first eight of 30. After registration 30/30
  returned, min/mean/max 1.641/8.057/13.624 ms.
- Eight CPUs online. At 6.788 s wm started automatically on the 3440×1440
  display. Four Showcase intervals counted 2799 background frames in
  240.4 s. The xHCI CH340 carried the log and subsequent shell calls.
  [LNK follow-up](requests-LNK.md#finish-a-missing-run-after-reboot-mob-2026-12-13)
  records a stale host STOP after the previous boot. No new EHCI result.

## Preparing the first native NVMe comparison (2026-12-13)

The [offline comparison](../tools/a733_firmware/README.md#compare-a-read-only-a733-nvme-trial-205-mob-0023-205-prt-0023)
uses exactly the range printed by 205-DRV-0137. The recorded LBA 1 hash
alone cannot verify sectors 0 through 2047. Require one matching read-only
init and primary driver log and retain the build and firmware identifiers
with the run. The physical comparison and the separate absent-device case
are pending. No storage write is part of this test.

## First-person optics (2026-12-13)

Ubuntu on the Orange Pi 4 Pro showed the wide first-person view at
3440×1440. A 55-second software sample averaged 14.95 published frames/s
at a 15 fps target, three fish including the observer, six beams, low
detail and inference off. Switching between the two lenses kept the
renderer running. The maintainer then requested wide by default and
reported the beam sources visible against empty space. These are Ubuntu
observations only. The [native wm change](requests-APP.md#first-person-optics-and-the-water-surface-mob-2026-12-13)
and the matching MIND run remain open.

## The packager's `--trial` on the board, 2026-12-16

The shared window ran image d21bbb077, packaged with `--trial` (5e5058709: slot A on trial, one try), 10:37–10:49 UTC.
Logs on LEG9 in `~/.local/share/mind-bench/a733-window/`.
- **The agent never connected.** It printed `EFFECTOR: TRIAL IDENTITY REFUSED: NO KEPT AGENT ID; FALLBACK FILES NOT
  CHANGED` from 5.520 s and restarted every 31 s.
  - The rule is the agent's (801-EFF-0038): on a trial it does not write a kept agent_id.
  - On a Live boot the kept state is volatile in `ram:`, so the seeded owner ID can never be adopted.
  - Asked of EFF on internal-dev-messages (`EFF/2026-12-16T1100Z-MOB-a733-live-trial-refuses-the-owners-agent-id.md`).
- **init's bound returned the board.** init's 600 s refusal and restart did return it to Ubuntu by itself at 10:49:15,
  through U-Boot with the one-shot spent. This is the first time that return has been seen on this board.
- **Until EFF answers,** board images are packaged without `--trial`, and the effector485 cable is the way back.

## The second bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 12:37:47–12:55:46 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench
branch `claude/205-MOB-0023-a733-bench-1216b`, code c8c65ac1a. ISO before seeding `635c2b77…3f24`, seeded privately
with the owner ID, the firmware and `autorun-bg.msh` (`72a5821c…a913`). Not on trial, returned over effector485; the
original region was written back and verified at 12:57. Logs and files are private, on LEG9 in
`~/mind-wt/a733-notes/bench1216b2/`. Evidence for this board, this image and this boot only (MC-12.1).

- **Booted** with the one-shot spent; the manifest was verified (62 images, the test key), slot A, a Live boot.
- **The lock** was held from 12:35:50 to 12:57:11.
- **Over the cable:**
  - three files fetched (a screenshot, a still and a clip);
  - one `aic8800` restart with 0db3bd789;
  - the return by `reboot`.
- **Ubuntu came back** by 12:56:24. `restore-original.sh` then:
  - wrote p3 back and read it back (`2f58b4fc…`);
  - found the GPT unchanged, the EFI files unchanged and UOVNEXT.BIN 512 zero bytes;
  - found these running: `ascii-aquarium-telnet`, `ascii-clownfish`, `ConfigAgent`, `unorangevideo` and
    `uov-kms-console`.
- **Clean-up.** The 110 MiB images on the board were removed; the originals stay on LEG9.
- **Results:** Wi-Fi in 205-DRV-0141 (the firmware runs, the radio does not start yet); display in 205-DRV-0142;
  cameras in 205-DRV-0157.

## The third bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 13:22–13:30 UTC (the reboot into it at 13:22:02; the cable answered at 13:22:37), under
the coordinator's conditions of that day, after the NPU agent's fourth boot. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build, with `aic8800` rebuilt at b5b1b4377
(`d9ac4b67…`) and the manifest signed again. ISO before seeding `4ac347b5…09ae`, seeded privately with the owner ID,
the firmware and `autorun-selfview.msh` (`1f76d7e0…9342`). Not on trial, returned over effector485. The original
region was written back and verified at 13:31. Logs and files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b3/`.
Evidence for this board, this image and this boot only (MC-12.1).

- **The lock** was held from 13:20:47 to 13:31:28, after the NPU agent's fourth boot had returned.
- **Before staging,** under Ubuntu: chrony was synced and the RTC written (`hwclock -w`). The AXP8191 read 0x21 = 0xBE,
  and 0x2E = 0x2F = 0x0D.
- **Staging.** p3 held the original region (`2f58b4fc…`), was written, read back, and the one-shot armed.
- **Over the cable:**
  - the log;
  - three files fetched (two stills and a clip);
  - one `aic8800` restart with 781b69c45;
  - the return by `reboot` at 13:30:21.
- **Ubuntu came back** by 13:31:01. `restore-original.sh` then:
  - wrote p3 back and read it back;
  - found the GPT unchanged, the EFI files unchanged and UOVNEXT.BIN 512 zero bytes;
  - found these running: `ascii-aquarium-telnet`, `ascii-clownfish`, `ConfigAgent`, `unorangevideo` and
    `uov-kms-console`.
- **Clean-up.** The images on the board were removed.
- **Results:** Wi-Fi in 205-DRV-0141 (the radio starts; a passive scan of each band); display in 205-DRV-0142;
  cameras in 205-DRV-0157.

## The display boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 14:18–14:20 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` rebuilt at
542180b98 and `aic8800` at 781b69c45, the manifest signed again; packaged at 5b6c7bb8d with the link words
`npu-identity` and `a733-720p`. ISO before seeding `52f2ff08…2ccd`, seeded privately with the owner ID, the firmware
and `autorun-selfview.msh`. Not on trial, returned over effector485. The original region was written back and verified
at 14:21. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b4/`. Evidence for this board, this image and this
boot only (MC-12.1).

- **The lock** was held from 14:16:51 to 14:21:51.
- **Before staging:** chrony synced and the RTC written. The AXP8191 read 0x21 = 0xBE and 0x2E = 0x2F = 0x0D.
- **Staging:** p3 held the original region (`2f58b4fc…`), was written, read back, and the one-shot armed.
- **The boot:** MIND answered at 14:18:30.
  - `sunxi_display` re-timed HDMI to 1280x720 (205-DRV-0142).
  - The stick's self-view showed it.
  - The aic8800 scanned both bands (205-DRV-0141).
  - Returned by `reboot` at 14:20:36.
- **Restore:** p3 written back and read back; GPT, EFI files and UOVNEXT.BIN as before; the demo's services running.
  The images on the board were removed.

## The EDID boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 14:40–14:43 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` at
4c81e932a and `aic8800` at 781b69c45, signed again, packaged with `npu-identity` and `a733-720p`. ISO before seeding
`8e033b48…544e`, seeded privately with the owner ID, the firmware and `autorun-display2.msh`. Not on trial, returned
over effector485, restored and verified. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b5/`. Evidence
for this board, this image and this boot only (MC-12.1).

- **The lock** was held from 14:37:10 to 14:44:45.
- **Before staging:** the RTC was written, and the rails read 0xBE / 0x0D / 0x0D.
- **Staging:** p3 held the original region (`2f58b4fc…`), was written and read back, and the one-shot armed.
- **The boot:** MIND answered at 14:40:43.
  - The EDID was read and its mode kept; 720p was set and scaled at 45.7 s (205-DRV-0142).
  - The stick's clips were taken at both modes (205-DRV-0157).
  - The aic8800 scanned both bands: 20 networks and 5.
  - Returned at 14:43:28.
- **Restore:** p3 written back and read back; GPT, EFI files and UOVNEXT.BIN as before; services running. The images
  on the board were removed.
