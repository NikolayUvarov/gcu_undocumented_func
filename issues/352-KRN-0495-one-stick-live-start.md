# 352-KRN-0495 — Start the installer beside a working USB system

**Type:** boot and file service · **Owner:** KRN, delegated to LNK (Codex) for review · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** 352 · **Constitution:** MC-9.1, MC-9.4, MC-12.1, MC-12.3

## Problem

The PC needs to keep both working slots when an owner wants to install onto a separate disk. A normal boot cannot write a target. A raw ISO in place of the stick would destroy the working system.

## Plan

Pick a clean, pinned El Torito volume in the outer loader on the local console. Use the existing live handoff, signed boot set, RAM disk and installer. Keep the normal slot path as the default. Identify the source again in the service, even if USB storage presents a different disk first.

## Acceptance criteria

- [x] No key takes the usual path. Choosing Live leaves a trial count, the settings and the boot records alone. The signed manifest and keys meet the stick's floors.
- [x] Synthetic settings and agent state stay off the new disk. Refuse the source even by number and with a clone present. Test a distinct USB target.
- [x] Keep both confirmations. A cut mid-copy leaves no ESP. Boot the USB both ways after the cut.
- [ ] KRN/UPD review and the x86 USB image, ISO, power loss and rollback checks before landing.

## Related

[352-UPD-0048](352-UPD-0048-the-installer-onto-a-disk-of-this-machine.md), [352-KRN-0473](352-KRN-0473-every-disk-reaches-the-installer.md). Assigned by KRN on 2027-01-01 in the reply to LNK about the one-stick installer.

## Progress on 2027-01-01

The first PC stick was prepared from cf3e6caee8. See the [separate
hardware record](../docs/boards/intel-i9-9900k-b360m-d3h.md). That build
protects all USB devices and was prepared on a development stick with
both floors at zero. The review changes below have only run in QEMU.

Implementation 299364374d, test 3dee726c8e, x86-64 QEMU/KVM, OVMF, 4
CPUs, 1536 MiB, no NIC. The bootloader reads the MBR stick's records
before verifying the pinned image. No handoff or IDL change. The server
looks for the matching Live FAT boot sector inside the ISO on physical
FAT partitions. It withholds ambiguous reads and checks the MBR again
before writing. The Live system mounts no external apps or model volume.
It copies no working slot from the stick.

The [reproduction steps](../docs/portable-installer.md) gave 13 passing
cases in `tests/portable_installer.py` on the following staged pair.

| Image | SHA-256 |
| --- | --- |
| Outer EFI | `cb0525f7b351bf2be3da8140deb30dbd9019c878c09e61c63563874ef753edf8` |
| Live ISO | `00ca0955041677fc28c8c4bbf4a0255d135ce229c2130176d38c931096b741ef` |

- A cut mid-copy left no target ESP. The trial stick's whole image
  stayed unchanged. The same source started Live again and later took
  the default path. The driver exposes the first USB medium in Live.
  With two identical sticks it refused the visible clone even by number.
  With an empty USB disk of the same capacity first it offered that disk.
  Esc cancelled the offer. Both images compared unchanged.
- SATA/AHCI and NVMe, each 1 GiB, installed in separate VMs.
  `sfdisk --verify`, `fsck.fat -n` on both FAT partitions before boot,
  slot A confirmed, owner and agent canaries absent. Each target started
  alone through its MBR ESP. Its shell refused a second installation and
  started wm. Esc, wrong words and N left the partitioned disk unchanged.
- Default B, A after removal of B's signature, refusal at release floor 1
  and key floor 2, and a changed, short or missing ISO were exercised.
  An early test mistook the bootloader's printed example for the shell.
  It now waits for the prompt at the start of a line.

## Checks of the standard build

On the same x86-64 host with four virtual CPUs, the unchanged ISO
suite timed out on the emulated IDE copy under KVM (900 s). The
same test under QEMU TCG passed, including the independent disk
boot on AHCI. `tests/usb_image_smoke.py` passed using KVM, including
two USB devices, GPT logs, a clean shutdown, slots and EHCI reconnection.
The `powerloss` suite passed all 12 cut points into B and all four into
A. The six host installer cases, 12 boot record cases and five ISO
cases passed. These regression checks cover the ordinary build. Only
the separate staged-pair tests exercise the optional installer.

The KVM `rollback` suite also passed. After 608 seconds without the
fixture the trial was refused. Slot A returned under the same agent ID,
reported the fallback and answered the operation. KRN and UPD reviewed
the branch at `7be5e61192` and accepted the design. Two changes remain
before landing (review `63dd8905e4` on `internal-dev-messages`).
Add a timed x86 installer group to the local and CI gates. Distinguish
a disk withheld for an unreadable FAT from the boot medium in the
diagnostics and guide, retaining the refusal. The hardware record
above identifies the earlier build on the removable medium.

The separate [portable identity request](800-LNK-0023-keep-the-effector-agent-across-a-write.md#boot-medium-and-machine-identity)
covers the writer, [EFF](requests-EFF.md#boot-medium-and-machine-identity)
and effector-server 126. Preserve the medium ID across PCs and let
Effector identify each computer. A fresh installation must receive
its own marker. This follow-up is independent of installer acceptance.
