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

## Bootloader transport on 2026-12-19

Windows saw the bootloader as 18d1:d00d with CM_PROB_FAILED_INSTALL.
The USB serial matched the authorized Android unit. The Windows host
also had an unrelated POCO on a different port. Identify the intended
phone by serial and select the external camera by its USB parent.
Two capture devices had the same friendly name and product ID.

With usbipd-win 5.3.0 and WSL 6.6.87.2, Linux enumerated this handset
at 480 Mbit/s. Platform-tools 37.0.0 listed the matching serial when
the client had permission to open the USB node. On the original host
port, two attempts to read `fastboot getvar product` disconnected the
device on the command write. The operator saw the shutdown prompt.
In a third run, attachment alone left FASTBOOT visible on camera.
A direct USB bulk transfer of the same read query, using the advertised
interface 0 and OUT endpoint 1, then failed with errno 62. The USB
device disappeared and the camera showed the small line in the corner.
No command payload was downloaded for execution. No flash or erase
command was issued. Enumeration alone does not demonstrate a working
command channel.

### Working command path

The operator then connected the same phone through a USB 2.0 hub on
a different host path. The descriptors still indicated 480 Mbit/s.
With the same WSL client and the same serial, the queries now worked.
Between 12:23:30 and 12:24:13 UTC the client repeated four getvar
queries fifteen times. Product, unlock state and both boot and recovery
sizes matched all 60 times. The camera showed FASTBOOT after the first
successful series. Use this hub for further work. The change also moved
the host port and does not isolate a cause in either component.

| Read-only probe | Observation |
|---|---|
| `getvar product`, `getvar variant` | nitrogen, SDM EMMC |
| `getvar unlocked`, `getvar secure` | yes, yes |
| `oem device-info` | Device and critical unlock flags true, charger screen enabled |
| `getvar max-download-size` | 805306368 bytes, a transfer limit only |
| `getvar partition-type:boot`, `partition-type:recovery` | Both raw |
| `getvar partition-size:NAME` | boot and recovery each 0x3ffc000, dtbo 0x7fc000, vbmeta 0x1c000, abl 0x1fc000 |
| `getvar anti`, `version-bootloader` | Unknown variable for anti and empty version. The anti-rollback level is unknown. |
| `slot-count`, `current-slot`, `has-slot:boot`, sizes of boot_a and boot_b | Unknown variables. Use the observed unsuffixed partition names. |
| `max-fetch-size`, sizes of sdcard and external_sd | Unknown variables. No raw SD access established through this interface. |

Never treat the transport's reported byte limits as a partition table.
No image was sent and no fastboot boot attempt was made.

## Board description for a temporary first stage

These are source observations from Xiaomi's Android P release, GPL-2.0-only,
revision dc8e417a8d54d8c0893f19b97fb448d2a72b058d. Verify the actual
Android 10 hardware handoff independently before using these values.

- [Nitrogen board](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/dc8e417a8d54d8c0893f19b97fb448d2a72b058d/arch/arm/boot/dts/qcom/nitrogen-sdm636.dts)
  selects SDM636, board ID 32 revision 0, with PM660 and PM660L.
  The [display selection](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/dc8e417a8d54d8c0893f19b97fb448d2a72b058d/arch/arm/boot/dts/qcom/nitrogen-sdm636.dtsi)
  prefers a single DSI Tianma ILI7807D panel. The attached panel has
  yet to be identified.
- The [common SoC tree](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/dc8e417a8d54d8c0893f19b97fb448d2a72b058d/arch/arm/boot/dts/qcom/sdm660.dtsi)
  describes GICv3 at 0x17a00000 with redistributors at 0x17b00000,
  stride 0x20000, and the ARMv8 timer. SDC1 (eMMC) is at 0x0c0c4000.
  The removable card uses SDC2, a four-bit SDHCI-MSM-v5 at 0x0c084000.
- The [board wiring](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/dc8e417a8d54d8c0893f19b97fb448d2a72b058d/arch/arm/boot/dts/qcom/xiaomi-sdm660-common.dtsi#L432-L462)
  assigns card detection to TLMM 54, VDD to PM660L L5, and I/O to
  PM660L L2. The first read experiment should leave SDC1 untouched.
  Neither the wiring nor Android's card mount demonstrates boot ROM
  or ABL support for removable media.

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

[Mi Max 3 users](https://www.miuios.cz/twrp-problem-27223) reported
a recovery running temporarily via `fastboot boot`. Treat that as an
indication for a future test. It does not establish support on this
ABL revision or demonstrate SD boot.

Keep the tested USB hub path. Identify exact stock recovery materials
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
