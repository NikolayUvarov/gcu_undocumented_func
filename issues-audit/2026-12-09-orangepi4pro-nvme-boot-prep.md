# Orange Pi 4 Pro: NVMe allocation and Ubuntu boot-test preparation

**Date:** 2026-12-09 · **Owner:** MOB / Codex · **Task:** [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md) · **Constitution:** MC-12.1, MC-12.3

## Preparation state — 2026-12-09

The maintainer requested partitioning the installed SSD for Ubuntu and a future
MIND dual boot, and preparation of an NVMe boot test. The board remains on the
replacement microSD, running Ubuntu 1.0.6 and Linux `5.15.147-sun60iw2`.
Neither a reboot nor activation of the test was performed during preparation.

This supersedes the initial no-endpoint observation in the
[hardware inventory](2026-12-09-orangepi4pro-a733-audit.md) for this Ubuntu
configuration. The Gen1 overlay and bounded post-boot LTSSM retry enumerate
Realtek `10ec:5765`, model `HYV128X3(XT)`, firmware `VC400618`, as
`/dev/nvme0n1`. Capacity is 128,035,676,160 bytes. Before partitioning, no
recognized partition table or filesystem signature was present.

## Prepared disk

The maintainer-authorized GPT uses 512-byte sectors and aligned starts:

| Partition | Start sector | Sector count | Size | State and purpose |
| --- | ---: | ---: | --- | --- |
| p1 | 2048 | 1048576 | 512 MiB | FAT32, `EFI-SYSTEM`; reserved for future shared EFI files |
| p2 | 1050624 | 124508160 | 59.4 GiB | ext4, `UBUNTU-ROOT`; clone of the installed Ubuntu |
| p3 | 125558784 | 124510863 | 59.4 GiB | `MIND-RESERVED`; unformatted |

The Ubuntu clone preserves accounts, settings and installed packages. Runtime
mounts and transient logs were excluded. Its root has a new filesystem UUID;
its fstab points to that UUID and optionally mounts p1 at `/boot/efi`.
The vendor resize-filesystem unit remains masked. No MIND image, slot layout
or EFI executable has been installed. The MIND allocation may need a more
specific internal layout when the A733 boot contract is implemented.

## Prepared trial and recovery boundary

The first test retains the vendor bootloader, Linux kernel and DT on microSD.
An alternate initramfs selects the NVMe Ubuntu root after an early BusyBox
implementation of the existing bounded PCIe retry. This is an SD-loader /
NVMe-root experiment, not standalone firmware boot from NVMe.

The hook first restores the known normal SD boot script for the next restart,
then attempts PCIe recovery and verifies the expected NVMe filesystem UUID.
It changes no slot-power/reset GPIO. A missing device selects the SD root for
the current boot. A later mount failure may stop the current boot, with the
normal SD entry already restored for the following restart. Failure before the
hook runs still requires manual restoration of the SD script. Hardware boot
and these recovery paths remain untested.

`sudo a733-nvme-boot-test status|arm|disarm` controls the prepared trial on the
SD installation. `arm` checks the saved script, kernel, DT, overlay and special
initramfs hashes; it does not reboot. The original boot script is still selected.
The SD boot sectors, normal initramfs, environment and SPI flash were not changed.

## Validation completed

- `sfdisk --verify` passed; the unformatted MIND allocation has no filesystem signatures.
- A checksum comparison of the copied `/usr` and `/boot` found no file-content differences; expected helper/directory timestamps differed.
- The unmounted Ubuntu partition passed all five `e2fsck -fn` phases, exit 0.
- The unmounted EFI partition passed `fsck.vfat -n`, exit 0.
- The alternate initramfs passed independent uImage header/data CRC, gzip and cpio checks; required hooks were present.
- The actual initramfs BusyBox parsed the scripts and exercised the non-trial skip. An isolated unpacking exercised the missing-SD fallback and propagation of the changed `ROOT` through the actual `ORDER` script.
- On the running board, the early PCIe helper skipped the already-present NVMe without MMIO writes. Its early-boot register path was not exercised.
- After the copy and filesystem checks, the root remained on microSD and the active boot script still matched the saved normal script. Kernel storage messages showed no new I/O or ext4 error.

Private scripts, UUIDs, partition dump, boot files, logs and launch instructions
are saved on the board under `/home/un/nvme-prep-20261209/` and locally under
`D:\OrangePi4\mind-port-20261209\nvme-boot-prep\`. They are board-specific
experiment assets, not a supported MIND image writer.

## Hardware trial — 2026-12-10

The prepared one-shot trial was armed after refreshing the Ubuntu clone and
another clean offline `e2fsck -fn`. A real restart selected `/dev/nvme0n1p2`
as `/`; its UUID matched the prepared NVMe filesystem, and the boot ID changed.
The initramfs log confirmed that the normal SD script was restored before
selecting NVMe. The kernel enumerated the namespace before mounting its ext4
root. The controller still logged `Speed change timeout`, then used a Gen1
x1 link; this is not a claim that the native PCIe problem has disappeared.

A 16 MiB random temporary file was written with fsync and read back using
direct I/O; both SHA-256 values matched. No I/O or ext4 error was seen in
the inspected boot storage messages. The SD was mounted read-only and
`boot.scr` matched `boot-sd.scr`. A second real restart returned to the
expected SD root; `a733-nvme-boot-test status` reported normal SD boot.
The aquarium was restarted there. The MIND allocation remains unformatted.

This verifies **Ubuntu on an NVMe root, loaded by the SD boot chain**, and
the normal next-restart return to SD. It does not verify boot without SD,
a cold power-on, deliberate missing-device/filesystem failures, sustained
SSD reliability, or MIND on A733. The private record contains both boot IDs,
UUIDs, the read/write hashes and the storage log.

## Remaining acceptance

1. Exercise cold power-on and failure recovery on this exact configuration.
2. Complete the separate A733 firmware/kernel/storage port before claiming MIND
   or permanent dual-boot support. The shared EFI partition is only prepared space.

The EDK2 candidate built through Effector was also downloaded after the
maintainer prepared `/opt/ConfigAgent/transfers` on i9. Archive size and SHA-256,
and the separate FD/uImage hashes, matched the build record. It is saved locally
under `D:\OrangePi4\mind-port-20261209\firmware-candidate\`; it was not installed
or booted as part of this experiment.
