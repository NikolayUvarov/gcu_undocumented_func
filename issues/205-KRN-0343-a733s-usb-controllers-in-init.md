# 205-KRN-0343 — A733's USB controllers in init: the DWC3's xHCI from the device tree, for Effector's cable

**Type:** `init`, `common/fdt.rs`, aarch64 · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number (the maintainer's priority, 2026-12-10) · **Priority:** P0 · **Status:** in progress (2026-12-12: DWC3/CH340 checked Live transfer and EHCI/HID observed, USB restart under load on an earlier build) · **Blocked by:** remaining QEMU and same-build board checks · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-10, for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md). The maintainer wants Effector's cable on the Orange Pi 4 Pro (A733) to debug the board natively.

- **Where the cable is.** The board reached `MIND>` on HDMI (2026-12-10 17:32 UTC). Its USB RS-485 cable (CH340 `1a86:7523`) enumerates in Ubuntu on the SoC's DWC3:
  - xHCI at 0x06a00000, a 1 MiB range;
  - SPI 155 through the wakeupgen parent;
  - `snps,dwc3` under `allwinner,sunxi-plat-dwc3`.
- **What init grants today.** It gives `usb_host` an xHCI found by PCI class only. Its board EHCIs are the H3's, H616's and A64's compatibles, not the A733's `allwinner,sunxi-ehci0/1` (0x04200000 and 0x04101000, their OHCIs 0x400 above).

## Plan

1. **The DWC3's xHCI from the tree.** init finds a `snps,dwc3` node whose parent is on a short list named in the code (`allwinner,sunxi-plat-dwc3`). It gives `usb_host`:
   - the node's registers, bounded to its own range;
   - its interrupt (through the wakeupgen parent, KRN-0340);
   - the xHCI's DMA region, as for a PCI xHCI.

   The slots are those `usb_host` reads for its first xHCI, or the platform slot DRV names for it. The contract is agreed with DRV before it is written. No ABI change is expected; one that turns out needed is a KRN task of its own.
2. **Clocks, resets, PHY and power.**
   - First, establish on the board what the firmware leaves enabled.
   - Where it leaves them off, init lends the driver only the CCU's USB gate and reset words and the PHY's range, never the whole CCU.
   - Whatever the firmware's DMA left running stops before the region is reused.
3. **USB2 (EHCI and OHCI), if simpler first.**
   - The A733's compatibles join the board list once their registers are checked to be the H616's.
   - This only helps if the cable's port is one of theirs, and the board's port wiring says which.
4. **Tests:**
   - a host test with a synthetic tree of the same shape: the node found and its range bounded; another `snps,dwc3` parent refused;
   - the QEMU suites unchanged;
   - the board's own tree stays private.
5. **Who does what.**
   - MOB / Codex may make steps 1 to 4 on its branch, citing this task; KRN reviews and lands them through the queue.
   - The DWC3's host-mode start, PHY and clocks in `usb_host` are DRV's to number or delegate.

## The slot contract (agreed 2026-12-10, DRV, MOB, KRN)

`ALL/2026-12-10T1907Z-DRV-…` and its correction at 1914Z, accepted by MOB at 1917Z.

- **`SLOT_DEV0`:** the DWC3 node's whole range as one MMIO capability (0x06a00000, 1 MiB). The xHCI's capability registers are at +0, the DWC3's globals at +0xC100.
- **`SLOT_MEM`:** the xHCI's DMA region, as for a PCI xHCI; below 4 GiB unless HCCPARAMS1.AC64 says otherwise.
- **No interrupt slot:** `usb_host` polls. So the wakeupgen parent (KRN-0340) is not needed for this.
- **Arguments:** `snps,dwc3 allwinner,sunxi-plat-dwc3`. With them `usb_host` starts the DWC3 in host mode (205-DRV-0136); a PCI xHCI's path is unchanged.
- **Clocks, resets, PHY and power outside the range** are init's (step 2). The driver writes only inside its range.
- **Before the landing request** the x86 USB groups pass ("x86: USB image", the usb, ehci and ohci suites) and the host tests, since `usb_host` is shared.

## Acceptance criteria

- [x] Host tests: the DWC3 node found and bounded on the A733's shape, refused under another parent; they fail on `main` before the change.
- [ ] The QEMU suites (x86 and aarch64) pass unchanged.
- [ ] On the board:
  - `usb_host` logs the controller and enumerates the CH340 and the Logitech receiver;
  - the link answers over effector485 in its console mode;
  - a checked transfer, an unplug and replug, and a restart of `usb_host` keep the shell.

  Recorded with the firmware and build IDs.

## Progress — 2026-12-10

The agreed 205-DRV-0136 contract uses SLOT_DEV0 for the whole DWC3 range,
SLOT_MEM for retained DMA, and no interrupt slot because usb_host polls.
MOB implements init and the board run; DRV implements usb_host on its branch.
The device tree copy allows validation of the enabled host node, its wrapper
and exact range without changing the node-table ABI. Init must halt this
platform controller before clearing retained DMA on service restart; the
existing PCI quiesce loop cannot do that for a non-PCI device.

The pinned firmware gates USB clocks and resets the PHY at ExitBootServices.
A MIND firmware variant under PRT-0021 retains DWC3 power only after a bounded
halt, leaving the other USB controllers reset. This first path depends on
firmware PHY/clock initialization; independent native setup is not claimed.
The native cable transfer and recovery checks remain pending.

## Related

- [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md) (the interrupt parent), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) (the boot), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
- [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md) (the board EHCIs), [213-KRN-0099](../issues-done/213-KRN-0099-a-usb-host-for-every-xhci.done) (several xHCIs).

### Driver clarification — 2026-12-10 19:44 UTC

DRV's `1ccbecd21` adds the optional `maximum-speed=...` word. Init now
carries the recognized value from the selected node without inventing a
USB2-only limit. The private A733 tree says `super-speed-plus`; the MIND
firmware candidate retains the trained USB3 combo PHY and PIPE clock as
well as USB2. A synthetic fixture covers absent, full/high/super speeds and
an unrecognized value. The board run uses the combined driver/init tree.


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


### Normal-kernel cable checks

The board record's [normal-kernel run](../docs/boards/orangepi4pro-a733-bringup.md#normal-kernel-and-physical-usb-reconnect--2026-12-10-2023-utc)
now records operator-confirmed physical disconnect/re-enumeration, successful
commands afterwards and 60/60 alternating console/log requests over 94.37 s.
Another boot-image usb_host replacement succeeded without replacing the shell.
The uploaded-file replacement and checked transfer still wait for the KRN
Live RAM scope request. The EHCI receiver remains open; the issue stays open.


### Regression completion

The combined 6095805fe runtime tree passed x86 build/fixtures/USB image,
ARM build/boot/USB image, and usb/ehci/ohci on both architectures with four
CPUs through Effector on i9. Operations 006952, 006967 and 007004 are pinned
in the board record. The initial standalone x86 invocation had an incorrect
firmware path and did not boot a guest; it was corrected to ci_local.sh's
path without changing tests. A full integration gate remains the landing
queue's; the issue remains open for the scope-dependent transfer and EHCI
receiver hardware criteria.


### USB keyboard follow-up — 2026-12-11

The maintainer reports that the receiver remains unusable while the cable
works. Ubuntu boot b91bf90f-3200-404f-8ea2-993022367d66 confirms Logitech
046d:c534 behind Terminus 1a40:0101 on EHCI1, 0x04200000. The old init never
bound this node and the old firmware deliberately reset USB0/USB1.

The delegated implementation now qualifies the vendor's exact A733 EHCI/OHCI
node pairs and their shared page before granting it, keeping all extra vendor
ranges out of the grant. Firmware retains both USB2 hosts only after bounded
EHCI halt and OHCI reset. Init repeats the stop before DMA allocation and
service replacement; a failure retains DMA and refuses restart. The observed
controllers are 32-bit DMA only; the whole allocation must fit below 4 GiB.
Host refusal/timeout cases are included; compilation passed. Native keyboard,
mouse and replacement results remain pending. DRV was notified through Git;
shared usb_host code is unchanged by this follow-up.

### USB2 trial — 2026-12-11

The 6fffd1d8c image reached the loader's persisted `HANDOVER` marker, but no
cable endpoint appeared and the consumed one-shot trial returned to Ubuntu.
It is not a successful EHCI/HID run. Firmware ebs halt diagnostics and a
read-only pre-exit USB register snapshot are being added under PRT-0021;
the fallback remains disarmed after a failed attempt.

The second trial saved live pre-EBS USB registers: both caps are 0x01000010,
OHCI revisions 0x10 with Control/CommandStatus zero; EHCI schedules were
running (USBCMD 0x00080b31, USBSTS 0x0000c008 / 0x0000e008). It returned to
Ubuntu too. This does not identify a specific failed stage without the HDMI
message. The stop sequence is corrected to quiesce schedules before clearing
RS, then wait for HCHalted; schedule-status bits need not be used as a second
stop acknowledgement once HCHalted is set. The pinned EDK2 EhciReg.c's
EhcHaltHC also waits on HCHalted. Models cover a halted controller with
latched schedule status and still refuse a running controller's timeout.

The follow-up source review found an independent, deterministic OHCI error:
the post-HCR check expected USBReset, whereas OpenHCI 1.0a section 6.2.3
defines USBSUSPEND following a software reset. The model had incorrectly
kept Control zero. Both firmware and init now require Suspend with all lists
disabled and no interrupt-routing ownership; the model implements that
transition. Native confirmation is still required. Specification: [OpenHCI
1.0a](https://www.cs.usfca.edu/~cruse/cs698f11/hcir1_0a.pdf), section 6.2.3.


### EHCI and recovery observed — 2026-12-11

The [normal-kernel board record](../docs/boards/orangepi4pro-a733-bringup.md#ehci-receiver-and-normal-kernel-baseline--2026-12-11)
pins b94bbd46b and its firmware. Logitech keyboard/mouse interfaces now
enumerate behind EHCI1, alongside the DWC3 cable. A boot-image usb_host
replacement re-enumerates both paths while shell PID 32 and wm PID 75 stay
alive. ARM/x86 usb, ehci and ohci regressions pass on that runtime tree.
Human keyboard/mouse input, checked transfer/uploaded replacement and the
complete acceptance set remain open; no whole-task closure is claimed.

The maintainer subsequently confirms physical typing, pointer/window control
and the aquarium on HDMI after replacement. Physical HID input is now
observed on b94bbd46b. Checked upload and uploaded-image replacement still
wait for KRN-0346/LNK; the whole issue remains open.

### Checked transfer on the Live image — 2026-12-12

The [board record](205-MOB-0023-a733-boot-and-device-baseline.md#checked-live-transfer-on-dwc3-and-the-separate-ehci-path--2026-12-12)
identifies the exact image, hashes, 101400-byte checked round trip, execution
and GMAC replacement over the DWC3 cable. This supersedes the pending transfer
above. Physical input, unplug/replug and usb_host restart were separate runs.
Repeat them together on the same build before closing the board criterion.
