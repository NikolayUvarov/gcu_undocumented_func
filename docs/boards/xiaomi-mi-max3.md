# Xiaomi Mi Max 3 (nitrogen)

[100005-MOB-0083](../../issues/100005-MOB-0083-xiaomi-max-backup-boot.md)
covers preservation of Android and evaluation as an AArch64 target.
There is no verified MIND boot on this handset.

## Read-only observations, 2026-12-19

The Windows host initially saw no second handset. After a port change
it saw a bootloader USB device without a working Fastboot binding.
MTP reported the model but no storage. Authorizing the host in Android
made [ADB](https://developer.android.com/tools/adb) available. Select
the exact USB serial locally on every call, especially with another
enrolled phone attached. Do not publish the serial.

The following are selected results from the authorized Android shell.

| Probe | Result |
|---|---|
| `getprop ro.product.model`, `ro.product.device`, `ro.board.platform` | MI MAX 3, nitrogen, sdm660 |
| `getprop ro.build.version.incremental`, `ro.build.version.release` | V12.0.1.0.QEDMIXM, Android 10 |
| `getprop ro.product.cpu.abi`, `cat /sys/devices/system/cpu/online`, MemTotal in `/proc/meminfo` | arm64-v8a, 0-7, 3821456 kB |
| `wm size`, `wm density` | 1080x2160, 440 dpi |
| `getprop ro.boot.flash.locked`, `ro.boot.verifiedbootstate`, `ro.boot.veritymode`, `ro.boot.secureboot` | 0, orange, enforcing, 1 |
| `getprop ro.crypto.state`, `ro.crypto.type` | encrypted, block |
| `getprop ro.boot.slot_suffix`, `ls -l /dev/block/bootdevice/by-name` | Empty suffix, 79 entries. mmcblk0 partitions include vbmeta 10, abl 37, dtbo 46, xbl 48, boot 68, recovery 69, system 77, vendor 78, userdata 79. No boot_a/boot_b pair. |
| `test -r /dev/block/bootdevice/by-name/boot` | False. The shell could not read /proc/partitions or /proc/device-tree/model either. |

[Android's boot flow](https://source.android.com/docs/security/features/verifiedboot/boot-flow)
associates orange with an unlocked device. This does not establish that
the installed ABL supports a particular RAM boot format. No changes to
the bootloader, partitions, recovery, Android installation or card were
requested by the host.

## Preservation

Copy the visible files in shared storage and on the portable card to
a restricted host directory. Include hidden entries and preserve exact
names in archives. This excludes private app storage, system partitions
and unmounted volumes. A running system can append logs and create
metadata between the source hash pass and the copy. Repeat the file
inventory and reconcile differences with a fresh read. Verify an
append-only file at the archived byte length. Keep paths, hashes and
all backup material on the owner's private disk.

With this Windows platform-tools client invoked from WSL, redirected
`adb shell -T` expanded LF to CRLF even for a tar stream. Raw tar
alignment failed. On this specific transport, undoing that conversion
across chunk boundaries restored alignment and matched the original
photo hashes. Never apply this conversion to an already binary stream.
Validate every entry against a device-side SHA-256 and re-read restored
files. Some Android filenames contain colons and are archive-only on
Windows.

## Boot options and evidence

- [Xiaomi's product sheet](https://www.mi.com/global/max3/specs/) lists
  Snapdragon 636 and a hybrid microSD slot. The board platform string
  identifies a family. [Xiaomi's source index](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/README/README.md)
  lists nitrogen-p-oss for Android P on sdm660. It is a hardware
  reference for a different Android release.
- [Team Win](https://twrp.me/xiaomi/xiaomimimax3.html) identifies
  nitrogen and describes flashing recovery and the dm-verity risk.
  An available recovery port does not establish a temporary RAM boot.
- The [upstream lk2nd list](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/Documentation/devices.md)
  includes [oxygen](xiaomi-mi-max2.md), a different board. The
  [reviewed SDM660 fork](https://github.com/djokcho/lk2nd-sdm660/blob/75700d74e83ffb88718119c4cfb099ab27c416c9/lk2nd/device/dts/sdm660/rules.mk)
  (BSD-3-Clause) builds Nokia B2N and Xiaomi lavender device trees.
  Neither tree targets nitrogen. No source or firmware was imported.

First establish a working Windows Fastboot binding and read product
and boot state from this unit. Identify exact stock recovery materials
and a way back to Android. If ABL supports one-time USB download to
RAM, test a nitrogen-specific, write-free first stage. Check reserved
RAM, interrupt controller, timer and display before handing off to
MIND. Validate SD host power, pin configuration and read-only block
access with a separate expendable card. Check the loader handoff
including the expected EFI environment or implement a board adapter.
The paired POCO image is board-specific.

An OTG flash drive additionally requires host role selection, VBUS,
mass storage and a boot reader. Android mounting a card and USB
download from a PC establish neither independent removable boot path.
Keep stock Android the default. Verify a temporary MIND boot followed
by stock cold boots with and without media before proposing a
persistent selector. A shared-storage backup cannot recover a broken
boot partition.
