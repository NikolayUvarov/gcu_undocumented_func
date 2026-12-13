# 205-PRT-0021 — Orange Pi 4 Pro (A733): the boot contract

**Type:** porting, firmware · **Owner:** `PRT`; the firmware and board work by MOB / Codex on its own branch under this number (agreed 2026-12-09) · **Priority:** P1 · **Status:** in progress (2026-12-13, trials 13 and 14, repeat network control and Ubuntu fallback observed, earlier flag consumption pending hardware qualification) · **Blocked by:** [physical boot trace](../issues-human/README.md#21-orange-pi-4-pro-early-boot-observation) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3, MC-12.9

## Problem

MOB's request of 2026-12-09, for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md); evidence in the [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

- **No UEFI from the vendor's U-Boot.** It disables `CONFIG_EFI_LOADER`, and MIND's board images start `BOOTAA64.EFI` through UEFI.
- **A layout that overlaps.** The vendor's boot package starts at byte 16793600, inside the region the H5/H618 SD layout uses.
- **A device tree MIND does not read yet.** It has no `stdout-path`, a UART compatible `allwinner,uart-v100`, and an interrupt parent (`allwinner,sunxi-wakeupgen`) between peripherals and the GIC. These are the kernel's part: [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
- **One UEFI candidate.** `by-ai-for-ai/edk2-a733` (v0.6.5) reports an SD chainload path through U-Boot and a native SPI boot. That is external evidence, not a MIND result.

## Plan

1. **The firmware path.** Either the edk2-a733 SD chainload or a U-Boot built with `EFI_LOADER`, chosen by MOB with PRT, keeping Ubuntu on the board as the fallback.
   - Its sources and licences are pinned in THIRD_PARTY.md.
   - A file that may not be redistributed goes to `proprietary/` by a fetching script, never into the repository.
   - No SPI write for the first boot.
2. **The SD layout.** No region of MIND's image overlaps the boot package. A board-catalog check refuses any layout that would.
3. **The handoff contract,** in `docs/boards/`:
   - the memory map and reservations (BL31 at 0x48000000, 16 MiB);
   - the device tree the firmware passes, and the exception level at entry;
   - PSCI 1.1 and the eight CPUs (MPIDRs 0x000 to 0x700);
   - the console: UART0 at 0x02500000, 24 MHz, 115200 8N1.
4. **The early UART trace,** from reset to MIND's bootloader and the kernel's first line, before the image is called bootable.
5. **Who does what.** MOB / Codex makes the firmware scripts, the board catalog entry and the image on its own branch, citing this task. PRT reviews what reaches `bootloader/` and `kernel/src/arch/`, and makes any part of it there itself. Code lands through the queue.

## Acceptance criteria

- [ ] The firmware's inputs are pinned (sources, licences, hashes), and a proprietary file stays out of the repository and the image.
- [ ] The SD layout is checked against the boot package's region by the build.
- [ ] The handoff contract is written in `docs/boards/` from the trace, not from the vendor's documents alone.
- [ ] A UART trace on the board, from reset to the kernel's first line, is recorded with the firmware and build IDs.

## Progress (2026-12-09)

[`tools/a733_firmware/build.py`](../tools/a733_firmware/README.md) implements
the EDK2 candidate build at pinned EDK2/platform revisions, applies the upstream
patches and validates the trampoline before making the vendor ARM-tagged uImage.
The local platform variant uses RAM-only variables and omits SPI FVB/FTW drivers;
the build emits its diff, licenses and source/toolchain/hash manifest. It never
executes the upstream deploy script or changes the supported board catalog.
A clean candidate build completed on i9 (Ubuntu 24.04, GCC 13.3.0), via
Effector operation `20261209185453.056578657_006315`, with source pins checked
and cached Git objects reused in fresh working trees. The explicit final FDF
region fills the complete 4 MiB volume. Matching the full UART `E` prologue
distinguishes the entry from repeated later UART checkpoints.
After merging into `fast-test`, Effector operation
`20261209190006.318750493_006317` tested own-branch commit `9d90d1bd6` on i9:
six packaging tests passed; U-Boot `dumpimage` accepted the container and
extracted bytes identical to the patched FD. Artifact hashes and the builder
hash matched; the firmware GUID index excluded SPI FVB, FTW and the logo driver.
FD SHA-256: `2e16ce2d83fcbbcd37a7c6b63bc3c38f23758515d87c01e731e06b5542154c91`;
uImage SHA-256: `55f06cd38a285c7f7a9113c1e3563ce09f2565c39a6240ed63dd025775ae0f7f`.
No kernel/loader/catalog/image-builder code changed, and no MIND QEMU or
hardware-boot claim is made by these firmware-tool checks.
The SD layout, actual firmware handoff and UART boot remain unfinished.

## Related

- [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md): the kernel's part.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md): MOB's tasks.
- [100004-PRT-0020](../issues-done/100004-PRT-0020-the-watchdog-backs-a-reboot.done): the watchdog behind a reboot on the H5.

## Initial bench update — 2026-12-10

The [bring-up record](../docs/boards/orangepi4pro-a733-bringup.md) separates
captured Linux DT/parser evidence, the tested Ubuntu NVMe-root boot and SD
return. At this initial update the UEFI candidate was staged but unbooted;
the subsequent native probe and loader trials are recorded below.
KRN-0340's implementation is on its own branch and in fast-test; local
FDT/watchdog/IR regressions passed, with remote builds/tests ongoing then.
The three-pin debug header is located in
the manual, but no USB-UART is connected yet. The physical MIND acceptance
criteria remain open.

## First-boot implementation — 2026-12-10

On `codex/205-PRT-0021-a733-firstboot`, the opt-in wrapper consumes and
reads back a state file before a watchdog or firmware trial, retaining the
normal Ubuntu script. A separate EFI probe records the firmware map/GOP,
protects DT reservations and installs the A733 tree before loading MIND.
This addresses the candidate's Linux-specific DT installation path without
changing the OS loader ABI or signed MIND volume. At the initial build,
hardware recovery, EFI execution and kernel entry were unverified; the
later results below distinguish the observed stages from native kernel entry,
which remains unconfirmed.

The probe at `1390748ee` passed the valid-DT and invalid-DT QEMU runs on i9
(Effector `20261210113550.286138925_006623`); both persisted their expected
log and reset. Eleven packaging/input tests also passed. The tested EFI
SHA-256 is `337e68dd9f5804641492b1ab642914539fa8ee30f834d33f51eccfc8582f160e`.
On the board, the watchdog-only trial consumed its flag and returned to SD
Ubuntu with a new boot ID, no failed-watchdog marker and the watchdog enabled
at kernel entry. The first firmware trial was refused before entry: the
vendor configuration disables `CONFIG_CMD_IMI`. The wrapper now requires
the captured command configuration, checks the image length and asks
`bootm` to verify its CRC instead. The refused flag was disarmed; no EFI
log or successful firmware handoff was inferred from that attempt.

With the corrected wrapper, EDK2 loaded the probe from the NVMe EFI
partition and persisted a log before resetting to SD Ubuntu. The log records
EL1, all eight DT CPU IDs, and the expected DT digest. It refused the second
DT reservation before installing the FDT. The pinned EDK2 `CoreAllocatePages`
requires reserved allocations at its AArch64 64 KiB runtime granularity;
the captured DT's 0x49342000 base is only 4 KiB aligned. The probe now rounds
reservations outward to 64 KiB and reports individual allocation/collision
errors. QEMU coverage includes that unaligned reservation and an unmapped
reservation. No MIND kernel entry has been observed yet.

The fixed probe at `056d11d00` passed all three QEMU cases and all twelve
packaging/input checks in Effector `20261210115103.370772101_006629`. The
older AAVMF accepts 4 KiB reserved allocations, so it did not reproduce the
new board firmware's refusal. On the actual board, the fixed probe protected
all four DT reservations, installed the FDT, recorded GOP 1920x1080 BGR at
0xfe000000, and reset to SD Ubuntu with the trial flag consumed. Exact hashes
and the private evidence location are in the
[bring-up record](../docs/boards/orangepi4pro-a733-bringup.md).

The confirmed-slot Live ISO now occupies the beginning of NVMe partition 3.
Its loader persisted HANDOVER on the board and the watchdog returned the
machine to SD Ubuntu; no kernel execution is inferred. The vendor-derived
EDK2 HDMI callback disables scanout at ExitBootServices. The candidate
builder retains the reserved GOP scanout for MIND, pending a new build and
hardware trial. The board record names the image and journal hashes.

The display-handoff candidate at `5d260ab9f` built locally, was merged into
fast-test `003819c4e`, and passed all twelve packaging/input tests. Artifact
hashes matched its manifest and the compiled HDMI callback is a single RET.
The board trial recorded `MIND-REACHED 1 2 HANDOVER` and returned to SD Ubuntu.
No user HDMI observation or UART trace has arrived, so kernel entry remains
unconfirmed. Ubuntu's SWIOTLB covered the old framebuffer; a temporary Linux
reservation moved that pool away, but a read-back-verified 8 MiB sentinel still
did not survive the watchdog reset. The diagnostic overlay was disabled and
Ubuntu's aquarium services restored. This failed capture method is documented
in the board record and is not substituted for the physical trace criterion.

The EFI probe now also reads the current exception level's SCTLR, TCR, TTBR0
and MAIR, plus ID_AA64MMFR0_EL1, before loading the child. This narrows the
unobserved EL1 memory-map transition without changing those registers or the
kernel. At `44964f3ce`, all twelve packaging/input checks and the four QEMU
probe cases passed locally on UN-LEGION9: EL1, EL2, invalid DT and unmapped
reservation. The same EFI completed a probe-only board run and returned to
SD Ubuntu in 63.5 s. The snapshot records EL1, MMU enabled, TCR `0x280803518`,
TTBR0 `0x13ffef000`, MAIR `0xffbb4400` and MMFR0 `0x101122`. The board record
names the exact firmware, EFI and log hashes. No MIND child ran in this
experiment, no MMU fault is established by these registers, and the native
kernel trace criterion remains open. The trial is disarmed and the aquarium
services are restored.

## Attended HDMI result — 2026-12-10 17:32 UTC

The maintainer observed `MIND>` with the already deployed HDMI-retaining
firmware and cd18692b5 watchdog-test kernel. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc)
pins the run, firmware and kernel. This supersedes the earlier absence of a
kernel observation; the UART-trace criterion stays open. The automatic return
to Ubuntu is consistent with the deliberately enabled watchdog test. No
loader or MMU correction was needed to obtain this observation.

## USB firmware handoff — 2026-12-10

For 205-KRN-0343 / 205-DRV-0136, the MIND firmware variant now identifies and
halts the DWC3 within a bounded wait before retaining its clocks and PHY.
It leaves the EHCI/OHCI blocks reset; if the DWC3 halt cannot be established,
the original USB power-down path remains. The callback allocates nothing.
This keeps platform power/PHY authority out of usb_host and does not claim a
native PHY driver. Init separately refuses an unusable inherited controller.

The pinned-source local build completed for both the firmware and its checked
uImage packaging. uImage SHA-256 is
`496aa034485fe004e03c9f5e48bb6196fbd41c7f55f54b56d3971d1996c7a51d`.
`tools/a733_firmware/test_usb_handoff.py` exercises the actual C halt helper;
the physical USB enumeration and recovery checks remain pending.

### Refused USB handoff — 2026-12-10

If the bounded firmware halt fails, the MIND firmware candidate now performs
the original USB reset/power-down and requests an EFI cold reset, without
returning to the loader. The consumed trial flag selects Ubuntu. If EFI reset
returns unexpectedly, the firmware stays stopped for the already armed trial
watchdog. Returning to MIND after gating the bus was unsafe: init's first MMIO
read could fault or stall before it could report a refusal. This recovery
branch builds against the pinned EDK2 platform; it has not been fault-injected
on the physical board. The successful handoff still retains both PHYs and
clocks and is unchanged.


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


### Native trial packaging — 2026-12-11

The first EHCI image's temporary packager put wm.conf into its source stage,
but the executable payload selector omitted it from the final volume. wm
therefore used its default background; the maintainer enabled the aquarium
interactively and confirmed its movement plus physical keyboard/mouse input.
This is a packaging omission, not an identified wm filesystem failure.

`tools/a733_firmware/package_native.py` replaces that temporary assembly. It
adds the supplied desktop and optional memory policy explicitly at the shared
root, reads them back from the completed ISO and records their hashes beside
the binaries. It does not write devices or claim persistent native storage.

### Superseding network results, 2026-12-13

[Trials 13 and 14](../docs/boards/orangepi4pro-a733-bringup.md#trial-14-with-the-same-agent-on-the-same-board)
exercised volatile agent state on the board. The active profile at
`ee6eb891b` is submitted for landing. Keep the enrolled ID on the
specific test target. Live state does not replace persistent storage.

### Network trial packaging — 2026-12-12

The 205-DRV-0140 installed Live image had no flow grant or server
configuration, even though its cable and Ethernet worked. The board
packager now accepts an explicit pinned token-none endpoint for a
heartbeat-only trial and an independent netbench peer. It reads back
the resulting policy and configuration from the ISO, and hashes the
slot's GMAC and network services. No command policy or agent identity
is copied. The request for Live private state remains open with KRN/EFF.

On the 8bfd4fefe trial the agent got the endpoint grant, read the owner's
configuration and could not persist its machine record. The gateway could
not write its audit. The new explicit `--link-only` trial keeps the console
and omits maintenance and remote updates while qualifying the wired link.
This avoids starting those services until they have writable scopes.

### Cable-only trial on NVMe — 2026-12-12

Verified b4431abd1 and fc21ab225 on the board with the link console and
a bounded benchmark grant. The latter logged manifest 3ff3588e6c218734,
54 checked images, 3440x1440 and the preferred EDID mode, a working xHCI
console, EHCI1 input polling and native Ethernet. The first returned to
Ubuntu via an ordinary cable reboot (12625), with the trial disarmed.
The second is a one-shot trial using the same unchanged firmware and DTB.
[Exact image identities](205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure).
The bootloader reads the Live volume into RAM. The UART trace, native
NVMe driver, durable update and slot rollback are still separate work.

### Ubuntu by default, 2026-12-13

[Trial 12](../docs/boards/orangepi4pro-a733-bringup.md#trial-12-on-the-board-and-return-to-ubuntu)
returned to SD Ubuntu with the one-shot flag consumed. The installed
wrapper checked firmware and DT inputs first. If an input failed, a
request could survive the fallback and select MIND on a later boot.

The generator now checks cancellation of the request before loading
those inputs. Host cases cover the default, a second boot, missing or
short state reads, write failure, stale readback, bad inputs and firmware
return. They simulate the commands and cannot establish ext4 durability.
A failed state write still needs inspection in Ubuntu. The installed
wrapper and both Ubuntu installations remain in place.
