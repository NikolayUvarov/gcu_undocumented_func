# Xiaomi Mi Max 2 (oxygen)

[100005-MOB-0083](../../issues/100005-MOB-0083-mi-max2-oxygen.md) tracks
data preservation and the first removable boot. No MIND image has been
validated on this model.

## Host observations on 2026-12-19

Windows platform tools returned zero rows in `fastboot devices` and zero
devices in `adb devices -l`. In the same session `usbipd list` showed the
existing POCO link, with no second phone or portable media device. The
WSL USB device tree had just the two root hubs and the POCO. This
leaves the second handset's model, lock state, Android build, panel,
partitions and storage encryption unknown. A host with free disk space
and no source device has no backup.

Verify the product before targeting a handset. For data access use
unlocked Android with [file transfer](https://support.google.com/android/answer/9064445)
or an [authorized ADB session](https://developer.android.com/tools/adb).
Copy DCIM, Pictures, documents, downloads and messaging media first.
Include the rest of shared storage and any mounted removable card.
Reconcile files, sizes and hashes where readable, and keep a private
list of errors and exclusions. A shared-storage copy excludes private
app data and is insufficient to restore the boot partitions.
[Xiaomi's unlock FAQ, Q4](https://www.mi.com/global/support/faq/details/KA-07238/)
warns that unlocking can erase data on encrypted devices. Keep the
bootloader state unchanged.

## Source evidence for a development boot

[Xiaomi's product sheet](https://www.mi.com/in/max2/specs/) lists
Snapdragon 625 and a hybrid microSD/SIM slot. The
[lk2nd device list](https://github.com/msm8916-mainline/lk2nd/blob/main/Documentation/devices.md#lk2nd-msm8953)
includes oxygen. The links below pin the reviewed revision. Board,
boot and block device code is BSD-3-Clause, including the Linux
Foundation notice in the target initialization source. These are
observations about source, without a device run.

- [Board description](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/lk2nd/device/dts/msm8953/msm8953-xiaomi-oxygen.dts)
  matches MSM8953 and distinguishes R61322 AUO and R63350 Tianma panels.
- The [MSM8953 project](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/project/msm8953.mk) enables SDHCI.
  [Block registration](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/lk2nd/hw/bdev/bdev.c) invokes the
  [SD path](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/lk2nd/hw/bdev/mmc_sdhci.c), which calls
  [target_get_sd_mmc](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/target/msm8953/init.c) for slot 2, four data lines.
  Failure to find a card is an explicit possibility.
- [Boot scanning](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/lk2nd/boot/boot.c) tries the ext2 reader on leaf
  devices, skipping small partitions below 16 MiB except boot.
  The [configuration reader](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/lk2nd/boot/extlinux.c) looks for
  `/extlinux/extlinux.conf` and selects a default entry.
  The Android fallback needs a correctly staged boot image.
- The [installation instructions](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/README.md#installation) place the
  secondary loader in the internal boot partition and the next boot
  image at a 512 KiB offset. A normal installation would change the
  existing boot layout. [USB boot from a host](https://github.com/msm8916-mainline/lk2nd/blob/de1b35f4bf19b2ea47339fa30e2fd54ca4d0cfca/Documentation/boot.md)
  uses a different transport from a USB flash drive attached through OTG.
  The inspected block registration establishes no OTG mass-storage boot.

## Staged validation

Keep Android as default. After data verification check whether this
particular bootloader permits a one-time RAM boot without writes. If
supported, use a temporary instrumented stage to identify RAM, panel,
timers and SD, then try a separate expendable card with an appropriate
MIND handoff. Record the actual payload format, device tree and first
console. Verify power cycling back to Android with and without the card.
Do not transplant the frost image or assume EFI from an extlinux parser.
Any permanent selector requires a separately verified recovery route
and restorable boot images first.
