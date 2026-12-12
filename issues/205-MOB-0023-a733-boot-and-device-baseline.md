# 205-MOB-0023 — Orange Pi 4 Pro: boot contract and device baseline

**Type:** board bring-up and firmware integration · **Owner:** MOB / Codex (maintainer's Orange Pi work) · **Priority:** P1 · **Status:** in progress (2026-12-12: HDMI 3440x1440, SD reads, Ethernet DHCP/TLS, reduced loaded latency and xHCI Live transfer observed) · **Blocked by:** [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md), [physical boot trace](../issues-human/README.md#21-orange-pi-4-pro-early-boot-observation), [PRT handoff review](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md), [EHCI serial](requests-DRV.md#ch340-on-ehci-pipes-and-polled-bulk-in-are-missing-mob-2026-12-12), [native SD](205-MOB-0025-a733-mmc-v5p3x.md), [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md), [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md), [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md), [native PCIe host](205-PRT-0023-a733s-pcie-host-after-the-firmware.md), [msh foreground wait](requests-APP.md#link-console-msh-waits-for-an-existing-foreground-wm-mob-2026-12-12), [aquarium controls](requests-APP.md#independent-aquarium-workload-controls-mob-2026-12-12), [aquarium light on sand](requests-APP.md#light-where-a-beam-reaches-the-sand-mob-2026-12-12), [Link responsiveness](requests-LNK.md#keep-the-link-responsive-during-a-shell-call-mob-2026-12-12) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer wants MIND on the Orange Pi 4 Pro (A733, 4 GiB), including its NPU and peripherals. The existing board images target H5/H618. The A733 vendor boot package overlaps their disk layout, its U-Boot disables UEFI loading, and its DT/resource bindings differ. A working Ubuntu installation is available on a validated replacement microSD. A bounded Gen1 link retry makes the HUADISK NVMe usable. Ubuntu's SD-loader/NVMe-root trial and return to SD are verified; native MIND boot/storage and SD-less boot remain unverified.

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

The aquarium milestone is additionally **blocked by** APP's [water/sand
switches and travelling-camera light correction](requests-APP.md#aquarium-watersand-switches-and-travelling-camera-light-correction-mob-2026-12-11).
The maintainer reports unnatural light with the moving third-person camera,
while fish-eye lighting looks natural. MOB checks the Ubuntu prototype too.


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
merged into fast-test as 53d2bfdef. Its presence on main requires a separate
landing. The [loaded transfers](205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure)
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

- [205-NET-0120](205-NET-0120-a733-loaded-latency-and-netbench-accounting.md) records the volatile netstack replacement over the checked xHCI CH340 cable. On fc21ab225 with dc6b55e03 the worst loaded RTT across three 16 MiB transfers each way was 13.9 ms. One missing echo before load and a separate unexplained idle spike are recorded there. The improved stack is in RAM until reboot. The default boot remains Ubuntu.
- The cable tests do not qualify the network agent. [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md) has host and QEMU directory checks. Service file writes and an agent heartbeat need EFF.
- [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md) tracks Ethernet identity and PHY after power loss. The current evidence is from warm starts only.
- A new link-only Live candidate was packaged locally from the 58a400e2d binaries with 7686737c7 tools (test-only difference). SHA-256 `07f3b9c0d81ee174633e3f35335dc0012c9436f720f20070a492f41b9d037841`, 96 MiB. Slot A readback matched init, vfs_server, netbench and the exact tested netstack. The configuration hashes match trial 6. The ISO reached wm and the aquarium under QEMU virt with ramfb. No installation or hardware result is claimed for that ISO.
