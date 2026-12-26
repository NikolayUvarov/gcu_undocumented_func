# Xiaomi Mi Max 3 (nitrogen)

[100005-MOB-0083](../../issues/100005-MOB-0083-xiaomi-max-backup-boot.md)
covers preservation of Android and evaluation as an AArch64 target.
RAM diagnostics have timing evidence of SDCC2 MBR and exFAT reads
(boots 33–34), the independent board tree reaching the MIND
parser at EL1 (boot 36), a 64 KiB workspace check within the
loaded Image (boot 37) and a temporary BootInfo readback with
the EL1 MMU and cache control bits clear (boot 38). Later probes
cover kernel placement without entry (39), a temporary identity
map (40), timer INTID 19 via the initial distributor view (48)
and an in-Image single-CPU device tree (49). The new loader and kernel
run to the reset instruction in QEMU with the eight-CPU description.
Version 5 of the Android helper launched the reviewed one-CPU RAM
package through a PC. [The measured return](#physical-ram-init-return-2026-12-25-utc)
is consistent with the ordinary MIND kernel running an EL0 task
through its checked waits. Android remains the default. No MIND
desktop, autonomous boot or usable dual boot has been demonstrated.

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

### Independent card check on 2026-12-19

With the portable card in a PC reader, match its exFAT volume ID, size,
sector size and partition offset before reading. Traverse the root and
descendants in a read-only capture. Include contiguous exFAT streams and
honour valid data length. On this unit every shared Android card file
matched by path, length and SHA-256. The only extra file was in Windows
volume metadata. Some clusters set in the allocation bitmap were outside
the active directory tree and filesystem metadata. Their origin is
unknown. A clean result from exfatprogs 1.2.2 `fsck.exfat -n` on a sparse
view with all live extents did not resolve that difference. Neither
that check nor the file digests test the whole medium. The partial device
capture was discarded at the owner's request. All file archives passed
a fresh SHA-256 read. No raw backup or recovery of deleted data is claimed.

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
These initial transport checks ended before the separate RAM trials below.

### Reusing the FASTBOOT share on the test hub

The first seven RAM tests used temporary shares. Releasing a share
on return to Android forced a new elevated `usbipd bind` on the next
trial. The [WSL USB guide](https://learn.microsoft.com/en-us/windows/wsl/connect-usb)
documents that a binding persists across reboots and ordinary
`usbipd attach --wsl` uses an existing binding without elevation.
The host firewall rule can expose shared devices to the local subnet.
Check the owner-approved scope before keeping any device shared.

On this bench, match the FASTBOOT instance with the enrolled USB
serial, check the hub path and reject an existing client. Keep Android
on the Windows ADB driver. For a timed share, verify the next run of
a one-shot Windows task that invokes the installed usbipd executable
with `unbind --guid` for that particular binding, including a valid
[end boundary for missed starts](https://learn.microsoft.com/en-us/windows/win32/taskschd/tasksettings-startwhenavailable).
On re-entry, compare the binding GUID and serial before attaching,
then verify `getvar product` again. Recheck boot completion and the
card on return. Keep serials and device GUIDs off the public record.
A dry run configured a seven-day trigger. The first live prompt
timed out after two minutes and the phone remained unshared.

On Dec 19 the second prompt succeeded. The elevated installer
verified the signed usbipd binary, the exact cleanup action and
its next run before returning the timestamp. The ordinary Windows
user could not query this SYSTEM task. The first WSL query
returned nitrogen and the handset was rebooted at 18:23:38 UTC.
At 18:24:16 Android had the volume mounted. A second ADB reboot
to FASTBOOT and WSL attach used the same persisted GUID, without
another prompt. The product matched and the second return began
at 18:24:33 UTC. Android was ready at 18:25:15. At 18:26:07 the
on-device inventory matched all 1,969 archived files. The Android
interface remained unshared. Expiry is scheduled, not yet observed.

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

## Android 10 boot format and RAM trial

Only two entries of the manufacturer's
[global recovery package](https://cdnorg.d.miui.com/V12.0.1.0.QEDMIXM/miui_MIMAX3Global_V12.0.1.0.QEDMIXM_83ae0d72cd_10.0.zip)
were read by HTTPS byte range on 2026-12-19. Metadata reported nitrogen,
V12.0.1.0.QEDMIXM, 2020-08-01. Both ZIP CRCs matched. The package's
boot.img was 35517770 bytes, SHA-256
`12430f5771edfc9c9bc89ee84e53db6ff1cd56fac7f6be8c782e996d37430f14`.
The complete OTA signature and the installed boot partition were not
verified. Only measured layout facts from the vendor package are used.

- Reading the first 48 bytes as `<8s10I` gives ANDROID!, kernel
  34697686 at 0x8000, ramdisk 809630 at 0x1000000, second size 0,
  second address 0xf00000, tags 0x100, page 4096, v0, OS word 0x14000148.
  These are header fields. The physical load address is unknown.
- Decompressing the first gzip member inside the kernel section yields
  an arm64 Image, text offset 0x80000, image size 51621888, flags 10.
  Walking the gzip remainder by big-endian FDT totalsize gives 60 trees
  and no trailing bytes. Only index 56 (zero-based) has board ID 32,0.
  Its length is 355482 and SHA-256 is
  `549885ab06856cd63c4717b85f77bf08eab1544f6898924a158905ebd273a9ad`.
- `fdtget -t x` on that tree gives MSM ID 0x159,0 and the same two
  PMIC tuples as the Android P board above. PSCI 1.0 uses smc, the timer
  reports 19200000 Hz. The memory node is a placeholder of four zeros.
  The display reservation at 0x9d400000 has length 0x23ff000. Do not infer
  a live plane, format or pitch from it. The removable controller node is
  /soc/sdhci@c084000 with width four and status ok.

The [RAM timer](../../tools/nitrogen_probe/README.md) uses the
[arm64 entry protocol](https://docs.kernel.org/arch/arm64/booting.html),
[Android boot header](https://source.android.com/docs/core/architecture/bootloader/boot-image-header)
and [Arm PSCI](https://developer.arm.com/documentation/den0022/latest/).
The minimal tree is independently written. Boots 35–36 below classify the loader handoff
without exporting its contents.

### One-time RAM entry, 2026-12-19

The tests at 3af04bce6 passed the wrapper and device tree checks. QEMU
8.2.2 virt, Cortex-A53, virtualization on, TCG and 256 MiB reported
guest-reset after 3.001 s and 9.001 s. On the actual unlocked handset,
the removable card was absent and Android was the default. The exact
serial, product and unlocked state were checked before each
`fastboot -s SERIAL boot IMAGE` over the USB 2.0 hub. The host sent each
12288-byte image to RAM. Times below are UTC. The camera filenames
record start of capture to the second, with gaps between frames.

| Timer | Image SHA-256 | Host start / boot OKAY | Last dark / first Mi frame |
|---|---|---|---|
| 3 s | `f0c3082d24bd9cc510c3c6560ff35e8e33335057f4b145498e4499d50effaf9e` | 12:49:37.983 / 12:49:38.125 | 12:49:43 / 12:49:44 |
| 9 s | `9dc159a64b60e671d43c8b4f13982f600e8c7a59692b108caaacc3819124ee5a` | 12:51:01.268 / 12:51:01.411 | 12:51:12 / 12:51:14 |

After **each** trial ADB on the same handset reported
`sys.boot_completed=1`, `ro.boot.flash.locked=0` and V12.0.1.0.QEDMIXM.
The second trial used `adb -s SERIAL reboot bootloader` from the first
successful return. The camera delay changed by roughly the programmed
six seconds. Together the two runs support temporary arm64 execution
and return to stock. A boot OKAY alone would be insufficient. Boot
reason strings differed (shutdown,userrequested and bootloader).
The host released the temporary Fastboot binding. No flash, erase,
partition selection or unlock command was issued.

### Storage identity after returning to Android

On the same unit after the second timer, Android 10 with
`sys.boot_completed=1` reported the following via ADB.

| Command | Result |
|---|---|
| `readlink -f /sys/class/mmc_host/mmc0/device` | /sys/devices/soc/c0c4000.sdhci |
| `readlink -f /sys/class/mmc_host/mmc1/device` | /sys/devices/soc/c084000.sdhci |
| `getprop ro.boot.bootdevice` | c0c4000.sdhci |

The boot device matches SDC1. Limit a removable-media experiment to
SDC2 at 0x0c084000. These paths do not establish that ABL leaves its
clocks, pads or regulators enabled. No preparation of the card is needed
for the RAM timer or for comparing a future sector read with a known
partition table. Keep fingerprints for that comparison private.

### Portable card reinserted and SDC2 clock check (2026-12-19)

After reinsertion, Android listed `disk:179,64` and mounted
`public:179,65` as exFAT. The path
`/sys/class/mmc_host/mmc1/mmc1:*/block/mmcblk1` was present.
`ro.boot.bootdevice` still reported c0c4000.sdhci. The mounted volume
identity and size matched the PC reader. A new on-device SHA-256 pass
matched every archived card file. The extra Windows metadata entry
was now visible. ADB shell could read the mounted tree but lacked
read access to /dev/block/mmcblk1 and mmcblk1p1.

The Android 10 FDT above names iface_clk and core_clk at SDC2, with
the same clock controller phandle. Its region begins at 0x00100000.
[Linux v6.12 GCC SDM660](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/gcc-sdm660.c#L1927-L1954)
and the [branch definitions](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-branch.h#L58-L69)
(GPL-2.0, register facts) identify AHB at offset 0x14008 and APPS
at 0x14004. Bit 0 is enable and bit 31 is clock off. The
[RAM clock reader](../../tools/nitrogen_probe/README.md) accepts only
stable complementary bits. This conservative sample does not implement
the kernel's full clock state machine. The timer experiments do not
issue any SD card command.

The third one-time boot used the USB 2.0 hub, the inserted card and
the 12288-byte `--sdc2-clocks` image built at c30ff6f06 (SHA-256
`878641d8dd9971fdde5e599c0c5acf1cd84230c19dc8e3fd399d6e531e1ab73e`).
All five host tests passed. QEMU 8.2.2 virt with synthetic register
words reset at 3.000, 9.001, 15.001 and 21.001 s for the four stable
cases and skipped the wait on rejected input. This checks the timing
code only.

On the handset, `fastboot -s SERIAL boot IMAGE` started at 13:41:50.686
UTC and reported boot OKAY at 13:41:50.834. The frame at 13:41:54
was dark and the one at 13:41:56 showed the Mi logo. This is closest
to the earlier 3 s control, consistent with both AHB and APPS clocks
disabled at handoff. The camera samples are about two seconds apart.
There is no register dump or zero-delay control to rule out an early
reset. Treat this as a hypothesis when preparing SDC2 initialization.

ADB returned `sys.boot_completed=1`, V12.0.1.0.QEDMIXM,
`ro.boot.bootdevice=c0c4000.sdhci` and `public:179,65 mounted`.
SHA-256 checks against the archive before and after this boot found
no changed or missing files and the same extra Windows metadata.
The host released the temporary Fastboot binding. This clock-only
trial did not read a sector or boot MIND.

### SDCC2 host probe inputs

In the same Android 10 OTA, `fdtget -t x` on the selected FDT under
`/soc/sdhci@c084000` returns `c084000 1000` for reg, `7d 36 0` for
cd-gpios (GPIO 54), `4e` for vdd-supply and `4f` for vdd-io-supply.
Following the two phandles gives pm660l_l5 and pm660l_l2 respectively.
The listed supply levels are 2950000 microvolts for VDD and
1800000 to 2950000 for VDD IO. These are configuration values.
The probe does not program the PMIC or infer card presence from SDHCI.

The [SDCC2 gate definitions](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/gcc-sdm660.c#L1927-L1954),
[branch halt logic](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-branch.c#L45-L113)
and [SDHCI registers](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L65-L104)
in Linux v6.12 are hardware references (GPL-2.0 family). The
[temporary host probe](../../tools/nitrogen_probe/README.md) requires
bit 31 clear and bit 0 set on both branches before host reads. It
uses a bounded poll and does not implement the Linux clock framework.

### SDCC2 power observations (2026-12-19)

On the Android 10 tree with SHA-256 starting 549885ab, following
the above phandles to their parents with dtc gives RPM resource
ldob 5 for VDD and ldob 2 for VDD IO. Both child nodes have
`qcom,set = 3`. These are RPM requests. Do not treat the resource
IDs as SPMI register addresses. With V12.0.1.0.QEDMIXM and a mounted
card, unprivileged `adb shell` could list 83 regulator class entries.
Reading regulator.0/name, debugfs regulator/regulator_summary,
mmc1/ios and the host runtime_status returned "Permission denied".
No privileges were changed.

The temporary power probe uses the Linux v6.12 SDHCI-MSM
[bit definitions](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci-msm.c#L40-L82)
and [v5 offsets](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci-msm.c#L182-L201)
as hardware references (GPL-2.0-only). Bits 3:0 at host +0x240
indicate pending power events. Bit 15 at host +0x20c enables pad
power switching. Neither reports voltage. The probe never changes
these words, TLMM, PMIC, or SDHCI power. Its only writes are the
same bounded temporary gate changes as for the host probe.

The power probe at ceb9d3c07 produced a 12,288-byte RAM image,
SHA-256 `18b1955f1a23080de25ff2e2d8c64f1ab9b085094002522ded6a5b4efb9c6b61`.
On LEG9, `python3 test_timer.py` passed five wrapper, timer and
clock tests and `python3 check_host.py` passed eight register
model tests. Repeating the three PowerTest cases on the payload
extracted from the hash-checked package gave the same results.
On LEG9 and on PCU via Effector (QEMU 8.2.2 on PCU), calling
`test_timer.qemu_reset` on that decompressed payload with the
default virt map reported guest-reset at 6.001 s on both hosts.
This tests early refusal of the model's unsuitable clock state.
It says nothing about real rail voltage or card access on nitrogen.

At 17:22:14 UTC before a possible sixth trial, the Android mount
still matched the archived volume. On-device SHA-256 matched all
1,969 backed-up files. The 1,970-entry set including the Windows
metadata matched the inventory after the fifth trial. The sixth
hardware trial is recorded separately below.

### SDCC2 pads and card detect

For the same stock tree (index 56), `fdtget -t x` returned e5 e6 e7 e8
for pinctrl-0 and e9 ea eb ec for pinctrl-1. The nodes live under
/soc/pinctrl@03000000. For each corresponding *_on and *_off config,
`fdtget -t i` on drive-strength and `fdtget -p` for bias properties gave
the following requests. These values are not live pad measurements.

| Group | Active, mA | Sleep, mA | Active bias | Sleep bias |
|---|---:|---:|---|---|
| sdc2_clk | 16 | 2 | disabled | disabled |
| sdc2_cmd | 10 | 2 | pull-up | pull-up |
| sdc2_data | 10 | 2 | pull-up | pull-up |
| cd (gpio54) | 2 | 2 | pull-up | disabled |

The downstream reg range is 0x03000000 plus 0xc00000. The Linux
v6.12 [SDM636](https://github.com/torvalds/linux/blob/v6.12/arch/arm64/boot/dts/qcom/sdm636.dtsi)
includes [SDM660](https://github.com/torvalds/linux/blob/v6.12/arch/arm64/boot/dts/qcom/sdm660.dtsi),
which inherits the [three tile addresses](https://github.com/torvalds/linux/blob/v6.12/arch/arm64/boot/dts/qcom/sdm630.dtsi#L718-L723)
from SDM630. The [pinctrl driver](https://github.com/torvalds/linux/blob/v6.12/drivers/pinctrl/qcom/pinctrl-sdm660.c#L1333-L1398)
uses NORTH for both GPIO54 and SDC2. Its offsets are relative to
0x03900000. This gives candidate GPIO54 input at 0x03936004,
bit 0, and SDCC2 pad configuration at 0x0399b000. The fifth RAM trial sampled
these addresses. Do not use the downstream range start as the
NORTH tile base. Linux driver licence GPL-2.0, tree
sources per their SPDX headers.

During the 2026-12-19 return, an ordinary Android shell could list
the regulator class and mmc1 directory but did not yield readable
supply measurements or /sys/kernel/debug/mmc1/ios. No Android root
or changes to permissions were used.

### Read-only pad comparison

The [SDM660 groups](https://github.com/torvalds/linux/blob/v6.12/drivers/pinctrl/qcom/pinctrl-sdm660.c#L1385-L1387)
put CLK, CMD and DATA bias at shifts 14, 11 and 9 and drive at 6, 3
and 0. The [pin configuration](https://github.com/torvalds/linux/blob/v6.12/drivers/pinctrl/qcom/pinctrl-msm.c#L283-L316)
uses 3 for pull-up with keeper support and 0 for no pull. The
[drive code](https://github.com/torvalds/linux/blob/v6.12/drivers/pinctrl/qcom/pinctrl-msm.c#L424-L460)
is half the mA setting minus one. These Linux v6.12 GPL-2.0 references
give mask 0xdfff, active 0x1fe4 and sleep 0x1e00 from the stock
requests above. Ignore bit 13. The [GPIO group](https://github.com/torvalds/linux/blob/v6.12/drivers/pinctrl/qcom/pinctrl-sdm660.c#L35-L54)
puts GPIO54 control at 0x03936000. Check mux bits 5:2 and output
enable bit 9 before interpreting input bit 0 in the next word.

The [pad reader](../../tools/nitrogen_probe/README.md) samples these
three words only. A match cannot establish which component configured
the pads or the voltage at the card.

### Fourth RAM boot with the card present (2026-12-19)

The `--sdc2-host` image at 1c30de674 (unchanged at 25f1c99b2) had
SHA-256 `f7d94ef42e96afc0ed2d1548c794286aae939cdbb249f3b274c05c57bb74b6d5`.
The hardware checks used the same phone, camera and USB 2.0 hub.
The host recorded `fastboot -s SERIAL boot IMAGE` at 14:14:31.042 UTC,
boot OKAY at 14:14:31.236. Camera frames show the backlight on at
14:14:53, dark at 14:14:55, Mi logo at 14:14:57 and 14:14:59.
The timing fits the 24 s branch. That path requires initially halted
AHB and APPS, both temporarily enabled, nonzero and non-all-ones
capabilities, stable samples and both inhibit bits clear. The host
power request was clear. The delay follows a check for both clocks
returning to their initial disabled state. This is indirect evidence
from one run. There is no capture of the register words, physical
rail measurement or transaction on the card.

Android reported boot complete, V12.0.1.0.QEDMIXM, c0c4000.sdhci,
lock state 0 and the original public volume mounted after checking.
Every archived file still matched by SHA-256. The only extra entry
was the same Windows metadata. Check the two rails and pad ownership
before attempting the first SD command. No eMMC controller access
or PMIC change is implemented by the probe.

On LEG9, five wrapper and QEMU tests and three Unicorn register tests
passed. The first fault-injection run hit an unmodelled PSCI call on
release failure. The corrected test stops at the reset entry, checks the
zero delay and both release attempts. No change to the payload was needed.

### Pad reader model checks (2026-12-19)

The 12,288-byte `--sdc2-pads` image from f5d549dac has SHA-256
`d5dcbfe708f2e32d900215618f58d23744dafc0920da8b80902fffa262ba4906`.
On acc-1 through Effector, `python3 -B tools/nitrogen_probe/test_timer.py`
passed five wrapper, timer and clock model tests. The QEMU delays in
that suite exercise the timer and clock paths only.

On LEG9 the register tests in `tools/nitrogen_probe/check_host.py`
used the uncompressed payloads from this image and the host image above
after checking both hashes. Two pad tests and three host and clock tests
passed under Unicorn. The model saw two rounds of three 32-bit reads
and no writes from the pad routine. It exercised both input levels,
other mux and output settings, changed samples and all-ones reads.
The handset measurements below are separate from these model tests.

### Fifth RAM boot with the card present (2026-12-19)

With the same USB 2.0 hub and card, FASTBOOT identified nitrogen and
accepted the 12 KiB pad image above. The host timed
`fastboot -s SERIAL boot IMAGE` from 15:40:01.407 to 15:40:01.551 UTC (Booting OKAY).
The camera still saw the backlight at 15:40:41, a dark screen at
15:40:43 and the Xiaomi boot logo at 15:40:45 and 15:40:47.
SHA-256 of the local 28-frame checksum list was
`500959cb3a43a7319bfb2de87b746443932944b037c680a0194c43f795d4c0d9`.

The timing fits the 42 s branch in [timer.S](../../tools/nitrogen_probe/timer.S).
That branch requires repeated stable samples, GPIO54 in input mode
with bit 0 high, and an SDCC2 word masked by 0xdfff matching neither
0x1e00 nor 0x1fe4. The word could still be zero. There is no raw
register capture or empty-socket comparison. This result cannot
establish card-detect polarity, electrical pad state or supply voltage.
Avoid using the input level alone to decide whether to power a card.
Check both supplies and preserve the observed pad configuration before
trying to take ownership. The pad reader issues no SD commands.

The temporary FASTBOOT share was removed automatically. At 15:41:26
UTC Android reported boot complete and the same public volume mounted.
At 15:42:17 UTC the device-side SHA-256 inventory matched all 1,969
archived files with none missing. All 1,970 file hashes, including
the extra Windows metadata, also matched the snapshot taken before
the fourth trial. Android still boots from c0c4000.sdhci.

### Sixth RAM boot, SDCC2 power and pad fields (2026-12-19)

With the same card and USB 2.0 hub, FASTBOOT accepted the power
image at ceb9d3c07. The host timed the RAM command from 17:36:16.001
to 17:36:16.142 UTC. The external camera showed a lit panel at
17:36:59, a dark screen at 17:37:01 and the Mi logo at 17:37:03.
The SHA-256 of the 28 local frame checksums in capture order was
`db07136418f3db3553818454c0f8ea7dd2cad2eac58ab59bd00a6ba63c7d2c4a`.

Of the programmed delays, 42 seconds is the closest match, allowing
for the capture gaps and boot overhead. This would require stable
samples, both host inhibit bits clear, the SDHCI power request clear,
no pending low four power event bits, vendor bit 15 clear and at
least one nonzero TLMM pad field under 0xdfff. This is a separate
boot from the fifth. It does not recover that boot's raw pad value,
establish voltage or prove a card transaction. No SD commands ran.

The temporary FASTBOOT binding was released. At 17:37:39 UTC ADB
reported boot complete and a mounted public volume. Android still
reported c0c4000.sdhci and V12.0.1.0.QEDMIXM. At 17:38:30 UTC
all 1,969 archived files matched the on-device SHA-256 inventory.
The entire 1,970-entry inventory matched the fifth return.

### SDCC2 supply map inputs

The selected Android 10 FDT names a 0x1000-byte SPMI core at
0x0800f000 and PM660L nodes at SIDs 2 and 3. The Linux v6.12
[PM660L description](https://github.com/torvalds/linux/blob/v6.12/arch/arm64/boot/dts/qcom/pm660l.dtsi#L61-L86)
(BSD-3-Clause) places direct regulators under SID 3. The
[regulator reference](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L2088-L2106)
(GPL-2.0-only) assigns bases 0x4100 and 0x4400 to L2 and L5.
This gives candidate peripheral IDs 0x341 and 0x344 for this test.

The Linux v6.12 [SPMI driver](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c)
(GPL-2.0-only, version checks, APID offsets and v5 count) provides
the layout reference. For v2 and v3, inspect the 512 words at
+0x800. For v5, use bits 10:0 of +4 for the count starting at
+0x900. Reject zero or more than 448 rather than crossing the page
or trusting a partial table. Compare bits 19:8 and count distinct
matches. No ownership, observer or channel registers are accessed.
The map cannot establish whether an RPM vote enables a rail.

In the first model run, PCU via Effector (QEMU 8.2.2 virt, EL2)
timed out waiting for the cb41c693b map image to reset. On LEG9
`-d int,in_asm` showed a data abort at 0x0800f000 (ESR 0x96000010)
then undefined instructions at 0x200. The virt machine has no
nitrogen SPMI controller. This image was never sent to the phone.
The revised map image installs a local 2 KiB vector table in the
second half of its first page. All entries branch to PSCI reset.
The ownership image uses the same vectors. A synchronous fault has no
coded delay. No inference about a rail follows from this case.

### Seventh RAM boot, SPMI map (2026-12-19)

At 5ca4dcf76, ten host tests with Unicorn and six packaging and
QEMU tests passed on LEG9. The same unpacked map image reset on
the absent controller in QEMU 8.2.2 on PCU via Effector in under
1 ms. The image sent with `fastboot boot` had SHA-256
`0d15ece8bb21309fa3c6dfbdd50aea7c731b5e4329289c1dcf3c086b8e5d29f8`.

With the card present the host timed the transfer from 17:48:00.729
to 17:48:00.876 UTC. The last lit FASTBOOT sample was at 17:48:35,
the screen was dark at 17:48:37 and the Mi logo visible at 17:48:39.
SHA-256 of the 28-frame checksum list was
`9737fa7963a290cbb1b12403d369fe99239dcd38819b59eec10a85f7b62bb7ce`.
The best fit in the [delay table](../../tools/nitrogen_probe/README.md)
is 36 seconds, matching paired reads of each v3 map word with both candidate
IDs. This timing inference yields no raw register values. The probe
issued no PMIC commands and no card commands.

Android V12.0.1.0.QEDMIXM reported boot complete with the same card
mounted at 17:49:17 UTC. At 17:50:09 all 1,969 archived files matched.
The additional file seen on earlier returns was still present.
Before reading regulator status, establish the observer channel mapping,
access permissions and rail identity. Neither the rail voltages nor a
native sector read have been verified.

### V3 channel selection

The Android 10 tree used here (SHA-256
`549885ab06856cd63c4717b85f77bf08eab1544f6898924a158905ebd273a9ad`,
`/soc/qcom,spmi@800f000`) selects EE 0 and reserves channel 511.
It puts the configuration window at 0x0800a000 (0x3000 bytes) and
the observer at 0x09400000 (16 MiB). The v3 operations in the
[Linux v6.12 driver](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c#L1609-L1623)
use the v2 [configuration offset](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c#L1561-L1565)
and [observer offset](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c#L1249-L1264).
Configuration word i is at 0x0800a700 + 4i. Its low three bits
provide the IRQ and write owner EE in this layout. At EE 0, observer
offsets would be 0x8000 times the APID. This probe reads no observer
register and issues no command. An owner match alone does not establish
read access, a valid regulator type, an active vote or supply voltage.

### Eighth RAM boot, candidate ownership (2026-12-19)

At c87746883, acc-1 produced the same 12,288-byte image twice
through Effector. SHA-256 was
`9ff1c7ecd26864b03fb4ad99d014608ce8fa999f34022a671cf6ffa6e4627c6a`.
Six packaging and QEMU tests passed on acc-1. On LEG9, twelve
Unicorn tests passed and both ownership cases also ran against the
unpacked image. PCU via Effector reported a guest reset in under
1 ms on the absent SPMI controller in QEMU 8.2.2 virt.

On LEG9 a USB close stall on WSL 6.6.87.2
left the WSL controller busy. A disposable local x86 guest with
Linux 6.8.0-155-generic used its own vhci-hcd and a single forwarded
USB/IP connection to the Windows service. Its Fastboot 37.0.0
client used the same timed binding on the same USB 2.0 hub.
Check the exact Windows instance, hub path, binding GUID and absence
of another client first, then match the serial, product and unlock
status inside the guest. The Android interface stayed on Windows.

The host recorded `fastboot boot` between 18:55:01.510 and
18:55:01.648 UTC. The screen was lit at 18:55:24, dark at 18:55:25
and showed the Mi logo at 18:55:29. SHA-256 of the 43-frame checksum
list was
`fc1955455b4134a5bfa82d9295d3fbff363787f18ad70a27e7285aa7a58700d8`.

The closest [delay code](../../tools/nitrogen_probe/README.md#sdcc2-candidate-ownership)
is 24 s. This is consistent with two unique, non-reserved channels
whose ownership fields both differ from EE 0. Timing does not
identify either owner or decide read access through the observer.
No PMIC command, card I/O or flash write was issued by the probe.
Check the read permissions and the regulator status path without
changing ownership or making a supply vote.

Android V12.0.1.0.QEDMIXM reported boot complete and a mounted card
at 18:56:07 UTC. At 18:56:58 all 1,969 archived card files matched
by SHA-256. The full 1,970-entry inventory was unchanged from the
second timed binding test.

### EE 0 observer test

The Linux v6.12 [SPMI command format](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c#L1432-L1435)
and [read path](https://github.com/torvalds/linux/blob/v6.12/drivers/spmi/spmi-pmic-arb.c#L421-L443)
(GPL-2.0-only) use an observer channel for reads. For this v3 layout
the APID selects the peripheral. The low address byte and the byte
count minus one fit below opcode 1 in bits 31:27 for EXT_READL.
Observe completion at +8 and read data at +0x18. Refuse status bits
3:1. The [regulator definitions](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L106-L116)
and [common fields](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L184-L194)
(GPL-2.0-only) give type 4 or 0x21 at +4 for an LDO and
[software enable](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L257)
at +0x46 bit 7. The RAM test does not request a voltage or send
commands to the SD or internal storage devices.

### Ninth RAM boot, LDO software enable (2026-12-19)

At 0b95345eb, 15 Unicorn and six packaging and QEMU checks passed
on LEG9. The three observer cases also passed on the unpacked
12,288-byte boot image, SHA-256
`fb366efdf24d47f2463b60cb6d4cdfffa0e69ee9086aeb92d65292c9dc454897`.
The first local guest exited before matching the serial. The USB
hub still showed the bootloader. Polling for the enrolled serial
instead of a single sample after 1 s permitted a second attachment
and product check without re-entering FASTBOOT.

The guest sent the image between 20:10:23.071 and 20:10:23.211 UTC.
The screen was lit at 20:11:16, dark at 20:11:18 and showed the Mi
logo at 20:11:20. SHA-256 of the 58-frame checksum list was
`0f51abf588b53a134604ee2c55e0ca4b21ff4d23e3ca6a12f6f808aa7e610a6c`.
The [54 s code](../../tools/nitrogen_probe/README.md#sdcc2-observer-reads)
fits two LDO type responses and two matching enable reads with bit 7
set on each device. The earlier owner result did not preclude these
observer reads. No write command to either PMIC peripheral was sent.
The enable bit alone gives neither the voltage setting nor a measured
output voltage.

Android V12.0.1.0.QEDMIXM reported boot complete with the card
mounted at 20:11:58 UTC. At 20:12:50 all 1,969 archived files
matched. The full 1,970-entry inventory was unchanged.

## Android confirmation on the bench (2026-12-19)

The [Android helper](../../tools/nitrogen_probe/once/README.md)
at 55fd465da uses the ADB shell for the host side. It has no
persistent boot flag. With JDK 21 and SDK 34 on LEG9, `build.sh`
produced a signed APK with SHA-256
`4d0ef6e52423c0268d473894edfe7a15e288c257476f53275f58f4c405f717e1`.
All four host tests in `test_confirm.py` passed. On a disposable
Android 14 x86_64 emulator, the activity and `confirm.py --mode preview`
completed a round trip. Additional ADB shell checks rejected reuse,
a mismatched ID, a concurrent request and confirmation from an old
dialog after replacement. Dismissal left the request unapproved.
Process termination and a 61 s wait each cleared a pending request.

On nitrogen with V12.0.1.0.QEDMIXM (API 29) `adb install` succeeded.
The installed base APK matched the host hash. Activity Manager accepted
the launch while the lock screen was showing. The shell provider
returned armed, absent for a different ID, waiting, cancelled, then
absent for the original ID. No reboot was requested. Physical touch
approval and handoff to FASTBOOT from this app remain unverified.
Only the previous direct PC tests have booted a payload here. The
helper currently covers preview and the read-only pad test only.
An autonomous request with no PC still needs an early boot consumer.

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

Keep the tested USB hub path. Check the actual DT handoff, reserved
RAM, interrupt controller and display before handing off to MIND.
Validate SDC2 power, pin configuration and read-only block access with
backed-up media. Check the expected EFI environment or implement a
board adapter. The paired POCO image is board-specific.

An OTG flash drive additionally requires host role selection, VBUS,
mass storage and a boot reader. Android mounting a card and USB
download from a PC establish neither independent removable boot path.
Keep stock Android the default. Verify a temporary MIND boot followed
by stock cold boots with and without media before proposing a
persistent selector. A shared-storage backup cannot recover a broken
boot partition.

### SDCC2 setpoint inputs

For the matching L660 PLDOs only, Linux v6.12
[selects the FTSMPS426 operations](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L1624-L1629)
for [subtypes 0x46, 0x47 and 0x49](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L149-L151).
The [read path](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L932-L943)
uses a little-endian millivolt pair at +0x40, with
[1504 to 3544 mV in steps of 8](https://github.com/torvalds/linux/blob/v6.12/drivers/regulator/qcom_spmi-regulator.c#L563-L565)
(GPL-2.0-only). The first grid point at or above the tree's
2950 mV request is 2952 mV. Treat this as a comparison target only.

### Tenth and eleventh RAM boots, L2 and L5 (2026-12-19 UTC)

Same nitrogen unit, hub, card and isolated guest. These images only
request SPMI observer reads. Each has a separate timing table in the
[probe guide](../../tools/nitrogen_probe/README.md). Times are host
observations. The camera cannot measure rail voltage.

| Boot | Image and SHA-256 | Guest start to OKAY | Last lit, dark, Mi logo |
|---|---|---|---|
| 10 | b33f6f74d setpoint `461161a9d521453bdf73f0729f0fba4329d2af7e160e2d64051ca574b999e1bb` | 20:18:30.500 to 20:18:30.653 | 20:19:06, 20:19:07, 20:19:09 |
| 11 | 69cf0f71f band `54dd46de4b45e5b6632b1e24f36a160854afdbad5cf5dcc311d67508aaac6c0c` | 20:27:46.600 to 20:27:46.747 | 20:28:51, 20:28:53, 20:28:55 |

The first interval fits 36 s, meaning two stable enabled grid values
but L5 different from 2952 mV. The second interval fits 66 s, meaning
both settings at 2960 mV. The 72 s case for 3000 mV would end around
20:28:59, after the observed logo. Both checks require subtype 0x46,
0x47 or 0x49. No raw register values were transferred. Neither timing
establishes that the host can drive CLK, CMD or DAT. No SD command ran.

The SHA-256 digests of the 61 and 87 frame lists are respectively
`586f9e78883d8a087c9f12a2a0dd5f0a2840f7782e951e36322763ee503a4047`
and `901f1e0f1e4f162d9acfd41aa25e5c671643fa2d523f6a3f0e9352b2512cca55`.
On LEG9, check_host.py passed 17 and 19 model tests respectively.
The two relevant tests passed again on each extracted payload.
test_timer.py passed six wrapper and model checks on each revision.

At 20:19:47 and 20:29:32 Android reported boot complete, V12.0.1.0.QEDMIXM
and the card mounted. At 20:20:39 and 20:30:24 respectively all 1,969
archived files matched SHA-256. Both complete inventories had identical
1,970 entries including the same extra metadata. The one-week FASTBOOT
binding remained registered but inactive in Android.

### Twelfth RAM boot, SDCC2 source selection (2026-12-19 UTC)

The [SDM660 source table](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/gcc-sdm660.c#L728-L750)
places the SDCC2 APPS RCG at GCC+0x14010. The XO selector is
[zero](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/gcc-sdm660.c#L239-L244).
Use the [divider encoding](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-rcg.h#L9)
and [RCG2 fields](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-rcg2.c#L22-L46)
with [M/N/D programming](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-rcg2.c#L383-L418)
(Linux v6.12, GPL-2.0, register facts). For 400 kHz the masked CFG is
0x2017 and the low bytes are 01 fc fb. For 144 kHz these are 0x201f
and 03 e9 e6. The [source probe](../../tools/nitrogen_probe/README.md)
only compares the current state to those values.

On LEG9, 228ef9295 passed 21 model tests, two on the decompressed
payload and six wrapper/QEMU tests. Temporary image SHA-256
`214e7f6e6c50e846acae278899b1ec95728cf23a425450b0caa53d55d29a8d7a`.
The isolated guest started the RAM boot at 20:39:44.371 and returned
OKAY at 20:39:44.509. Camera samples show light at 20:40:07, dark at
20:40:09 and Mi at 20:40:11. SHA-256 of the 54 frame list
`67a0c338570a17f09026c9044011ee8112a7518c24b2f07f34be3705c8e743b9`.

The elapsed time fits 24 seconds. That path requires both branches
disabled and halted, CMD equal to root off, stable fields, XO selected
and CFG divider encoding 0 or 1 without fractional or hardware mode.
The boot did not establish an identification clock or send SD commands.
No pin rate was measured. Simply enabling APPS with this inherited
setting would not select the 400 kHz entry.

Android reported boot complete at 20:40:51 with the same mounted card.
At 20:41:42 the 1,969 archived file hashes matched and the entire
inventory matched boot 11 byte for byte. The FASTBOOT binding was idle.

### Thirteenth RAM boot, temporary 400 kHz selection (2026-12-19 UTC)

The [update protocol](https://github.com/torvalds/linux/blob/v6.12/drivers/clk/qcom/clk-rcg2.c#L103-L126)
sets CMD bit 0 and polls until clear (Linux v6.12, GPL-2.0).
[The gated probe](../../tools/nitrogen_probe/README.md) only touches
SDCC2 clock registers. It checks that APPS and AHB stay halted at
each readback and restores the saved fields after the requested
setting. It does not test a running clock. On LEG9 at 4355a6fd7,
23 register model tests, two tests on the extracted image and six
wrapper/QEMU checks passed. The model includes a stuck update, a bad
target readback and failed restoration. Image SHA-256
`12d3e74dfc1f2374d12834f3ecd8c47993e7f5fd555ca97b2db65dd8b6503442`.

Windows no longer enumerated the second USB camera and the first
attempt stopped before an ADB reboot. For indirect timing use host
time at the midpoint of an ADB `cat /proc/uptime` call minus Linux
uptime minus the guest send time. Use seven samples after one boot.
The preceding 24 s camera observation gave a median 28.143 s from
guest send to kernel start (range 28.136 to 28.148). On the gated
image, the guest started at 20:53:50.183 and finished at 20:53:50.321.
Median 52.191 s (range 52.187 to 52.202). The difference of 24.048 s
fits the 48 s branch, where target and original values both matched.
This inference assumes comparable Android boot overhead. No camera
or raw register trace confirms this run. Do not infer a bus frequency
or a successful card command.

Android reported boot complete and a mounted card at 20:55:17.
The 20:56:10 verification matched all 1,969 archived hashes. The
full 1,970-entry inventory was byte-identical to boot 12. No eMMC
access, SD command or change to the Android boot target was requested.

### Fourteenth RAM boot, clock branches running (2026-12-19 UTC)

The [host snapshot](../../tools/nitrogen_probe/README.md) at
97426a936 passed 26 model tests on LEG9, three on the extracted
payload and six wrapper/QEMU tests. Image SHA-256
`abe6d6e334bc7885f98e5000bfeb9b11ebc6f74d8211db2bfc03d7d5c12ef581`.
A stale path in the local wrapper first stopped before reboot.
After fixing the path, FASTBOOT accepted the RAM image between
21:17:47.333 and 21:17:47.476. The initial Android check ran before
the volume was mounted. At 21:18:49 the mount and build matched.
The calibrated uptime estimate was 4.176 s (4.171 to 4.184),
consistent with immediate reset. This version cannot distinguish
an exception, a release timeout and a late clock readback. It is
not evidence for any particular host state. At 21:19:40 all
1,969 archived files matched and the full inventory remained
byte-identical to boot 13. The next trial separates mismatches
after both gates report halted, without relaxing the restore guard.

### Fifteenth RAM boot, restored readbacks (2026-12-19 UTC)

Image 26f612b46, SHA-256
`92ce400cae14f0e9102b6d116892aaaa274e5516177e0ac243487177d2da6951`,
passed 27 model checks, four on the extracted image and six wrapper
and QEMU tests on LEG9. FASTBOOT started at 21:22:25.240 and reported
success at 21:22:25.384. The seven uptime estimates after Android
mounted the volume had median 64.044 s, range 64.022 to 64.054.
This fits the 60 s path of **that image**. It requires matching
samples with no inhibit, at least one low clock bit set, stopped
branches and matching source readback after restoration. The code
exits before classifying power on this path. The time cannot
identify a clock bit or explain the previous immediate reset.
Android reported boot complete and the volume mounted at 21:24:06.
All archived hashes and the full inventory matched at 21:24:58.
The next image checks power first and separates the 16 clock codes.

### Sixteenth RAM boot, host versus card clock (2026-12-19 UTC)

The [running probe](../../tools/nitrogen_probe/README.md) at
98d2a6b16 passed 28 model checks on LEG9, five repeated on the
unpacked image and six wrapper/QEMU tests. Image SHA-256
`eabd13603c420b46ff6b13001e8acc21eea8f90a57614851857d90934d1ef58f`.
FASTBOOT started at 21:27:51.852 and reported success at 21:27:51.995.
The first seven uptime estimates gave 82.411 s median. At 21:29:52
Android had booted from c0c4000.sdhci, built V12.0.1.0.QEDMIXM,
and mounted the volume. The second set gave median 82.294 s,
range 82.272 to 82.303. At 21:30:44 the 1,969 backed-up file hashes
and the 1,970-entry inventory matched boot 15.

After subtracting the estimated overhead this fits the 78 s code
in this version. That path requires no inhibit, no power request,
no pending low power event bits and clock nibble 3 in both samples.
This would mean internal clock enabled and stable, output and PLL
enable clear. It does not establish the pin rate, pad state, rail
voltage or a response from a card. No host, pad or card write was
issued. Check the card and command line levels, inherited divider
and supply state together before attempting the first clock pulses.

### Seventeenth RAM boot, paired supplies and host (2026-12-19 UTC)

The first emulator attempt on 734329a23 stopped on an unmapped
second page, before deployment. The model at f241d6632 maps the
entire 8192-byte image and checks all exception vectors starting at
4096. LEG9 passed 30 model cases, two repeated on the unpacked image
and seven wrapper/QEMU tests. Package SHA-256
`8e8a646e53d963feae563afe4b7932f74f979b6d69f75d1323d37fc00fc4076f`.

FASTBOOT reported success at 21:36:13.274, following the request at
21:36:13.135. The median of seven uptime samples after the Android
mount was 69.899 s (69.880 to 69.913). This fits 66 in that version,
which requires both PLDO settings equal to 2960 mV, successful gate
and restoration checks, clear power bits and a full host clock word
different from 3. Boot 16 classified only the low nibble on a
different startup. No line result follows from either test.
Android boot and mount checked at 21:38:01. At 21:38:51 all
archived hashes and the complete inventory matched boot 16.

### Eighteenth RAM boot, divider class and line status (2026-12-19 UTC)

Image 46a0bfb15, SHA-256
`e330fc78ace78c78438f806a0f82863216df758f381c8bd5dcf2b8e66fcc27a6`,
passed 30 model cases, two on the extracted payload and seven
wrapper/QEMU checks on LEG9. FASTBOOT ran from 21:46:01.872 to
21:46:02.012. After Android mounted the volume at 21:49:14, seven
uptime samples gave a median 153.631 s (153.625 to 153.648).
This fits the 150 s branch requiring both programmed supplies at
2960 mV, internal clock stable and enabled, card output disabled,
no power request, divider class other than 0x0003 or 0x0103 and
CMD reported low. The result does not identify the divider or
the DATA levels. The host may not report pad voltage when its
power request is clear. Do not infer a shorted line. All archived
files and the complete inventory matched at 21:50:05. No controller
write or card command was attempted.

### Nineteenth RAM boot, CMD and pull fields (2026-12-19 UTC)

The b84f31c48 bias probe passed 32 model cases, two repeated on the
extracted binary and seven wrapper/QEMU checks on LEG9. SHA-256
`e2ce041775ebd9096fdc9a1e592a6674cac209250b67bca8c887ad464f8b3326`.
The guest requested the trial at 21:53:30.699 and returned success
at 21:53:30.839. At 21:56:00 Android had booted and mounted the
volume. The median estimate of 112.385 s (112.369 to 112.403)
fits code 108, CMD low and neither pull field set to 3. The field
interpretation follows the [pad comparison](#read-only-pad-comparison).
This does not identify either raw field or causality. At 21:56:51
the full inventory matched boot 18, including all archived hashes.

### Twentieth RAM boot, temporary pull-up comparison (2026-12-19 UTC)

At 758c2831c the [pull probe](../../tools/nitrogen_probe/README.md#temporary-pull-up-comparison)
changes only NORTH SDC2 bits 12:9, after checking both 2960 mV
settings, a low CMD sample and neither pull field at 3. It requires
a successful readback and repeats the host reads after the change.
The normal return restores only those fields, then checks the
entire pad word and the clock restoration. The exception path
goes directly to reset. It issues no card command.

On LEG9 34 model cases passed, including the delayed pull and
restoration error paths, and two were repeated on the unpacked
payload. Seven wrapper/QEMU tests passed on LEG9 and on acc-1 via
Effector. The acc-1 package index lacked both Unicorn packages.
Only LEG9 ran the register model. The private USB runner selected
the local image with SHA-256
`7758594c1279e64d17cf9f3f9da0e3c6e45340308a9460a385ade876e9030063`.
The guest requested the RAM boot at 22:05:53.301 and returned OKAY
at 22:05:53.442. The first uptime median was 142.071 s. Android
reported boot complete and the mount at 22:08:53. The second seven
samples gave a median of 142.457 s (142.448 to 142.467). This fits
the 138 s path. On that path CMD starts low, then CMD and DAT0–3
all read high in both samples with pull-ups selected, and the
restored pad and clock values match. This remains indirect timing
evidence on one board. The low reading on boot 19 does not show a
bad card. High inputs with pulls do not establish a card response.

At 22:09:45 the Android SHA-256 verification matched all 1,969
archived files and the entire 1,970-entry inventory matched boot
19 byte for byte. No persistent boot choice was changed. Before
sending commands, handle the inherited divider with the output off,
verify power event sequencing and test recovery from each timeout.

### Reproducing the boot 20 package comparison

On acc-1 (Python 3.10.12, zlib 1.2.11) the same revision gave SHA-256
`615d679b8b29253b881daf4337ec7a23dece5e8bf17279eb65e52fe8335719c5`.
Compare each gzip member separately, retaining the first member's
unconsumed device tree. On both builds the 8192-byte executable,
559-byte DTB and 512-byte empty ramdisk respectively had SHA-256:

- `133343cf2ea627dda769ab28fc431c8880054eea033f897039b5de0421948057`
- `b0a620f7c6b487e7a6ba77514d11b0a65695cc2de7fe60c8b3f1e54974dcebbb`
- `d994915f6fa1020492aaf3e154e89c3fac9c32eed94c28aaf20f9e1c9a5d5650`

On LEG9 (Python 3.12.3, zlib 1.3), changing only byte 9 of both
gzip headers from 3 to 255 in memory and recomputing the v0 header
identifier using the section lengths reproduced the acc-1 package
hash. Keep distinct pinned hashes for the two builds. No image
modified for this comparison went to the phone.

### Twenty-first RAM boot, internal clock only (2026-12-19 UTC)

On LEG9 a1f0c733e passed 36 Unicorn cases, two repeated on the
unpacked 8192-byte executable, and seven wrapper/QEMU tests. The
temporary image SHA-256 was
`80f52c5dad19407a95ecd3c410107ee5ec317d6e0377476863b4ff3a61769007`.
The guest started at 22:14:08.173 and returned OKAY at 22:14:08.314.
Android completed boot with the expected public mount at 22:17:39.
Seven uptime samples gave a median of 172.314 s (172.310 to 172.320).
This fits the **168 s failure**. Either the second stop did not
read back zero or the subsequent restoration did not read back
the exact initial clock word. The error path overwrites any prior
failure code. This result cannot distinguish the two, or establish
whether the first stop and internal start succeeded. No card output,
card command or voltage change was requested.

At 22:18:30 all 1,969 archived file hashes matched. The full inventory
comparison stopped because 15 files had appeared under Android app
storage. All previous 1,970 entries still matched. Saved the 15
additions (3,600,942 bytes) separately on the backup disk and checked
every hash against the source at 22:19:49. Binary reads through this
Windows ADB shell translated line endings. Base64 before transport,
strict decoding on the host and a digest comparison avoided that
conversion. Preserve the initial archive and check additions separately.

### Twenty-second RAM boot, stop status (2026-12-19 UTC)

On LEG9 28faa7d55 passed 40 Unicorn cases, four on the unpacked
executable and seven wrapper/QEMU tests. Temporary image SHA-256
`19b23799e7ca782055f467e0e6ce7f13518744be34cd1a3da11b3a71752fdcf9`.
The guest sent the boot request at 22:26:04.750 and got OKAY at
22:26:04.891. Android completed boot with the card mounted at
22:29:48. Seven samples gave 184.471 s (184.460 to 184.484).
This fits 180 s. The second stop read 0x0002 at the polling limit,
with internal enable, output enable and divider fields all zero.
Restoration read the exact inherited clock word. This branch cannot
show whether the first stop succeeded. Test the two stops separately
from the active state. The stable flag is read-only. An asserted
stable flag alone cannot demonstrate clock activity at the pin.

At 22:30:39 all 1,985 paths and hashes matched boot 21. The comparison
of the entire JSON failed because the array of additions came from
an unordered set. Separately checking the complete path-to-hash map,
sorted additions, empty change list and empty missing list succeeded.
Do not compare serializations of unordered lists as evidence of loss.

### Twenty-third RAM boot, two independent stops (2026-12-19 UTC)

On LEG9 12d713a52 passed 43 Unicorn tests, three on the unpacked
executable, and seven wrapper/QEMU tests. Image SHA-256
`97c04bb393e6274f9ff34da5a253c0c63ec2c89624e607fde68b18c108a95638`.
The guest sent the request at 22:35:00.951 and returned OKAY at
22:35:01.092. The Android mount was back by 22:39:13. The median
of seven samples was 214.561 s (214.548 to 214.573). This fits
210 s. That path reads exactly 2 twice at each stop limit, exactly
3 on internal enable without a divider, unchanged power and five
high inputs. The saved full clock, pad and GCC words match after
restoration. The result suggests that waiting for 0 at stop was a
bad criterion on this board. It remains indirect. This trial did not measure a clock edge,
read a card response or sector, or hand off to MIND.
At 22:40:05 the complete 1,985-entry path and digest map matched
boot 22, as did sorted additions, missing and changed sets.

### Twenty-fourth RAM boot, interface condition (2026-12-19 UTC)

The dcd53f8a7 model run had four failures. Earlier test delay codes
overlapped new ones and a persistent inhibit at cleanup correctly
took precedence over the pre-command check. Revision 4d86ccd0b
required the full restoration sequence for this image including the
overlapping delays. All 48 register tests, five repeated on the
unpacked image and seven wrapper/QEMU checks then passed on LEG9.
The executable was unchanged. Image SHA-256
`43c8e9a95a62c35673d821fd571b5eff84a140730da68934ac2b65784abbeab7`.
The guest sent the request at 22:56:17.901 and got OKAY at
22:56:18.043. Android had the expected mounted card at 22:58:35.
Seven samples gave 100.004 s (99.991 to 100.015). This fits 96 s,
a single read after output disable that differed from 0x0003.
It hides the command result. It does not establish that either
command reached a card. At 22:59:27 all 1,985 paths and hashes
matched. Require a bounded stop poll and a distinct command result.

### Twenty-fifth RAM boot, output preflight (2026-12-19 UTC)

The new delayed-read test first exhausted the deliberately short
timeout, then exceeded the emulator instruction limit at 19.2 MHz.
Model the counter in fixed 1 ms steps. On LEG9 0b53d1165 passed
49 register tests, six on the unpacked executable, and seven
wrapper/QEMU tests. Temporary image SHA-256
`3c722bd11bc3b0a8f0b08ff24c37dae69ee9b85ea545d4e5938cadd75dc3791c`.
The guest requested boot at 23:03:29.383 and got OKAY at 23:03:29.525.
Android mounted the card by 23:04:41. Seven samples gave 34.226 s
(34.220 to 34.243). This fits 30 s, before CMD0. The output clock,
power, lines or status did not meet preflight or the initial pause
failed. The output stop and host restoration checks passed on that
path. All 1,985 paths and hashes matched at 23:05:33. Split the
preflight checks before drawing a conclusion about the card.

### Twenty-sixth RAM boot, command preflight and cleanup (2026-12-19 UTC)

LEG9 558dabb3a passed 50 model tests, seven after unpacking and
seven wrapper/QEMU checks. Temporary image SHA-256
`d3cbb34f5a80499f462645ce716464d2c9fb841a15a5c80fda93bc21c1243043`.
The guest sent the request at 23:08:30.509 and got OKAY at
23:08:30.654. Android mounted the card by 23:10:55. The median
of seven samples was 106.887 s (106.864 to 106.900). This fits
102 s, an unconfirmed host restore or busy indication at cleanup.
That result can hide a preceding command result. All 1,985 paths
and hashes matched at 23:11:46. Separate the restoration checks
and allow time for the host to settle before interpreting a failure.

### Twenty-seventh RAM boot, command phase and inhibit (2026-12-19 UTC)

On LEG9 the model initially injected status before the restore write.
After fixing the injection point, 50eab5ee5 passed 51 register cases,
eight repeated on the unpacked executable, and seven wrapper/QEMU
checks. Temporary `--sdc2-identify` image SHA-256
`4acda63f63a725026b156f35064cbca3173e811057971da932c0070515345a23`.
The guest requested boot at 23:15:30.374 and got OKAY at 23:15:30.513.
Android was up with the card mounted by 23:21:35. All 1,985 paths
and hashes matched at 23:22:29.

Seven guest-to-kernel estimates from ADB uptime midpoints gave a
median of 328.540 s (328.495 to 328.557). With the calibrated boot
overhead this fits 324 s (36 + 288) in `identify.inc`. Two output
preflight samples passed. The CMD0 phase either failed argument
readback or saw no completion before its deadline. A command or
data inhibit persisted through the cleanup poll. This timing cannot
show whether CMD0 reached the card. CMD8 was not attempted on that
path. No data phase, eMMC access or power changes in this probe.
Check the host bus power request separately from the inherited PMIC
settings before another command attempt.

### Twenty-eighth RAM boot, SDCC2 bus request (2026-12-19 UTC)

On LEG9 39e412d9f passed 57 register cases, six repeated on the
unpacked image, plus seven wrapper/QEMU tests. Temporary --sdc2-bus
image SHA-256
`07e407d65a35c0b2ef23fa49914b30c314f47ca80694bcd72fecb1ae3159dabd`.
The request at 23:33:25.685 got OKAY at 23:33:25.826. Android mounted
the card by 23:35:08. At 23:35:59 all 1,985 paths and hashes matched.
Seven estimates gave 64.402 s (64.390 to 64.424). This fits 60 s,
a bus-on event acknowledged with the inherited high IO settings,
a matching 0x0d host request and high lines, then an off event
declined because the rails remained enabled. The host request,
mask, pulls and clocks passed restoration checks on this path.
No card output or command in this trial. Boot 29 tests the command
path during that request.

### Twenty-ninth RAM boot, interface condition (2026-12-19 UTC)

The first model run injected inhibit immediately after CMD0 instead
of after CMD8. It correctly stopped before CMD8 (120 s). After
separating the two injections, 19e3415d9 passed 61 model cases on
LEG9, four repeated on the unpacked program and seven wrapper/QEMU
tests. Temporary --sdc2-powered image SHA-256
`31c50ef94219c55a4eb55c8edb7afe9aad7bc0e4558ff7f660673829a5988c72`.
The 23:39:52.581 request got OKAY at 23:39:52.714. Android mounted
the card by 23:41:59. All 1,985 paths and hashes matched at 23:42:51.

Seven estimates gave 88.393 s (88.384 to 88.402). This fits 84 s.
That path requires bus on acknowledgement, completed CMD0 and CMD8,
the exact 0x1aa echo, a clean final preflight and host cleanup.
This is indirect timing evidence of card response on the actual
backed-up configuration. Compare boot 27 with the host request off.
No data transfer was attempted in this image.

### Thirtieth RAM boot, first sector attempt (2026-12-19 UTC)

The model first rejected the new HOST_CONTROL2 read. After including
this read in its allowlist, 72e9102c7 passed 65 register cases, four
on the unpacked executable and seven wrapper/QEMU tests on LEG9.
Temporary --sdc2-sector image SHA-256
`95aa15a8432d16a5bd05545138328ac2210ff68677b113b3cc1614bd5f3e3561`.
The request at 23:49:20.450 got OKAY at 23:49:20.582. Android mounted
the card by 23:51:32. All 1,985 paths and hashes matched at 23:52:23.
Seven estimates gave 95.025 s (95.015 to 95.038). Closest is the
90 s group. It combines early commands and restoration failures.
This gives no evidence of a successful sector comparison. Preserve
the command phase when a cleanup check fails.

### Thirty-first RAM boot, select and status guards (2026-12-19 UTC start)

On LEG9 29b36cbd3 passed 66 register tests, five repeated on
the unpacked executable and seven wrapper/QEMU tests. Temporary
--sdc2-sector image SHA-256
`0fcf243fe502528729399bc11669f2b37607b7631bfcdd66bbd830fd086ad8cc`.
The 23:55:46.065 request got OKAY at 23:55:46.202. Android mounted
the card by 00:02:24 UTC the following day. All 1,985 paths and
hashes matched at 00:03:15. Seven estimates gave 359.554 s (359.534
to 359.559). This fits 354 s, inhibit at cleanup before CMD7. The
code does not distinguish a slow completion from a protocol error.
CMD13 and CMD17 are unreachable on this path. Add a bounded idle
wait before each command and retain the precise stage on failure.

### Thirty-second RAM boot, idle polling (2026-12-20 UTC)

On LEG9 0a35d3b90 passed 66 model cases, five on the unpacked
executable and seven wrapper/QEMU tests. Temporary --sdc2-sector
image SHA-256
`1715783e3a1a219025dfeddaf1a8de294bebbb6f57faf481bceda1d6877439b1`.
The request at 00:06:04.082 got OKAY at 00:06:04.218. Android
mounted the card by 00:09:04. The 1,985 paths and hashes matched
at 00:09:55. Seven estimates gave 143.147 s (143.136 to 143.164).
This fits the 138 s inhibit group, after a compatible high-capacity
OCR and before the post-CMD2 idle check. The group also includes
a rejected OCR or missing CCS with an inhibit. Do not infer the
CID was read. Separate these outcomes before interpreting CMD2.

### Thirty-third RAM boot, first MBR match (2026-12-20 UTC)

The first model run missed a reset readback in its allowlist. After
including the read, 13ebf1b6f passed 67 register cases, six repeated
on the unpacked executable, and seven wrapper/QEMU tests on LEG9.
Temporary --sdc2-sector image SHA-256
`10b3fc3be5c176b02370d262df86c35ccfe8e82593dc5e7d4880bb4d4e139d31`.
The request at 00:13:53.360 got OKAY at 00:13:53.496. Android mounted
the card by 00:15:59. All 1,985 paths and hashes matched at 00:16:50.
Seven guest-to-kernel estimates gave 88.835 s (88.826 to 88.836).
This fits 84 s. The path requires matching high-capacity OCR, selection,
ready status, 128 FIFO reads for CMD17 at LBA 0, a clean completion,
the 0xaa55 word and LBA 2048 at offset 454, then cleanup. This agrees
with the PC reader's 1 MiB offset. The new pause before CMD2 is one
possible explanation. The command-only reset path exits without a
read and cannot account for the match. Timing is indirect, not a dump
or a comparison of every byte. No MIND entry has been tested.

### Thirty-fourth RAM boot, MBR and exFAT (2026-12-20 UTC)

On LEG9 955e8a6a5 passed 68 register cases, seven on the unpacked
executable including bad volume fields, and seven wrapper/QEMU
tests. Temporary --sdc2-sector image SHA-256
`da1f3b16346491ca89c2d2572c063b2ccc943fa6b6ad8afb53b0920dfdca7853`.
The request at 00:20:04.732 got OKAY at 00:20:04.869. Android
V12.0.1.0.QEDMIXM mounted the card by 00:21:47. At 00:22:39
all 1,985 paths and SHA-256 hashes matched boot 33. All 1,969
originally archived files matched, with the same 16 additional
paths as before the trial. No missing or changed files. The
observation is limited to the enumerated tree.

Seven guest-to-kernel estimates from one boot gave a median of
64.880 s (64.864 to 64.890). This fits the 60 s path. On this
revision it requires the first partition at LBA 2048 in the MBR,
then a second single-block PIO read at exactly that LBA, the
exFAT name, offset 2048, shifts 9 and 7 (512-byte sectors and
64 KiB clusters), both signatures, transfer completion and host
cleanup. Both fixed reads match the PC reader's layout by timing.
No sector contents were exported. This does not demonstrate parsing
files, writing to the card, independent boot, or a working MIND kernel.

### Next boot boundary

The RAM applet receives an Android arm64 Image entry and x0 FDT.
Its [minimal tree](../../tools/nitrogen_probe/nitrogen.dts) has no
reserved-memory, GIC or framebuffer description. Before allocating
memory, check what the running ABL actually put in the tree and
establish all reservations. Do not guess a free range from the
advertised RAM size. The [MIND loader](../../bootloader/src/main.rs)
at 955e8a6a5 uses UEFI boot services, a memory map, the program
images and BootInfo. No EFI provider has been tested on this
handset. A first usable path needs a verified RAM-only adapter
or firmware stage with a safe map and return path. Test Android
again after the first MIND start. Do not replace boot or recovery
to select the first trial. The PC-assisted Android helper has no
MIND payload to start yet.

### Thirty-fifth RAM boot, live firmware tree (2026-12-20 UTC)

On LEG9 56f5832b6 passed 68 SDCC model tests, five handoff tests
including the exact payload at two relocated addresses and QEMU
virt (42.002 s), and seven wrapper/QEMU tests. Temporary --handoff
image SHA-256
`2b266cc9519a419c29f8a0ae943894eeff66f8d7d16a582571f91f589ad5b520`.
The request at 00:28:58.356 got OKAY at 00:28:58.499. Android
mounted the card by 00:30:17. All 1,985 paths and hashes matched
at 00:31:08. Seven estimates gave 40.319 s (40.302 to 40.328).
This fits 36 s. On this minimal input tree it means EL1, a memory
range covering the applet, one covering the FDT, no nonempty ranges
reported by common/fdt.rs reserved(), and no enabled GICv3 node
seen. It does not mean there are no firmware reservations.

### Board data for an independent handoff tree

From the same board 32 FDT in the Android 10 package identified
above (SHA-256 beginning 549885ab), use fdtget -l on /cpus and
/reserved-memory, fdtget -t x for reg, size and interrupts, and
-t s for compatible and enable-method. The fixed ranges follow.
Both memory cells are two words. Each interval is half open.

| Start | End | Use in source tree |
|---|---|---|
| 0x85600000 | 0x85700000 | WLAN guard |
| 0x85700000 | 0x85800000 | WLAN |
| 0x85800000 | 0x88f00000 | Excluded |
| 0x8ac00000 | 0x92a00000 | Modem firmware |
| 0x92a00000 | 0x94c00000 | DSP firmware |
| 0x94c00000 | 0x94e00000 | Modem bootstrap |
| 0x94e00000 | 0x94f00000 | Buffer |
| 0x9d400000 | 0x9f7ff000 | Boot display |
| 0x9f7ff000 | 0x9f800000 | Display timing |

Five size-only requests (8, 8, 20, 92 and 44 MiB for video, DSP,
QSEECom, secure and CMA) specify 4 MiB alignment, not fixed addresses.
Do not invent placements for these. The CPU IDs are 0–3 and 0x100–103
with PSCI. The interrupt controller at /soc/interrupt-controller@17a00000
describes distributor 0x17a00000 length 0x10000 and redistributors
0x17b00000 length 0x100000. The third interrupt in /soc/timer is PPI 3.
The independent probe only describes these facts, checks parser results
and stays inside its own Image. It has no allocator or hardware driver.

### Thirty-sixth RAM boot, board description (2026-12-20 UTC)

The first attempt to link the full board reader produced static
pointer tables. The linker rejected that image. Use the shared
tree, CPU and reservation walkers with direct field checks for
this diagnostic. The emulator instruction budget for this larger
tree was initially too small. The first CPU fault fixture also
renamed the PSCI node, making the method test unreachable. After
isolating the fixture, LEG9 4b7f5cde9 passed 68 SDCC model cases,
six handoff tests including relocation and QEMU (42.002 s) and
seven wrapper/QEMU tests. Temporary --board-tree image SHA-256
`330c9ece58617d8c63749d40018bb82f6d738bf3ab6cebc73fcdfa71888e491f`.

The 00:38:52.354 request got OKAY at 00:38:52.487. Android mounted
the card by 00:41:34. At 00:42:26 all 1,985 paths and SHA-256
hashes matched. Seven estimates gave 124.064 s (124.047 to 124.072).
This fits 120 s, the EL1 path with the expected GIC ranges, timer
PPI, SMC method, eight CPU IDs and nine fixed exclusions in the
tree. The probe supplied those entries. The result suggests they
survived the ABL handoff, not that the bootloader discovered them
or that the devices work. The probe did not access those ranges.
The tree does not resolve the five dynamic allocations. No other
core was started. No MIND kernel, EFI or independent boot yet.

### Thirty-seventh RAM boot, in-Image workspace (2026-12-20 UTC)

On LEG9, commit `ab4ee3fa4` passed 68 SDCC model tests and seven
wrapper/QEMU checks. Each of `--handoff`, `--board-tree` and
`--scratch` passed six host checks. The three QEMU virt resets
each took 42.002 s on its own virtual tree. The scratch tests
used the unpacked executable in Unicorn at two addresses, checked
write bounds, and injected malformed reservations, a colliding
initrd, partial memory coverage, FDT overlap and data faults.

Temporary [scratch trial](../../tools/nitrogen_probe/README.md#validate-an-in-image-workspace-on-the-boot-cpu)
image SHA-256
`1415d714f3335871757e52f6c77b2c740b4e707afe4491d8f0146a5e6fb805d7`.
The host requested the RAM boot at 06:15:39.869. ABL returned
`OKAY` at 06:15:40.003 and the USB guest reported `SENT` at
06:15:40.004. The median of seven estimates from Android
`/proc/uptime` was 160.346 s (160.321 to 160.357). This fits the
156 s delay after the EL1 board checks, volatile write and reverse
readback of 8,192 distinct 64-bit words in the 64 KiB region,
then clearing and checking for zero. The result is indirect.
The region was part of the Image, separated from its 16 KiB
stack by 4 KiB of padding. This gives no evidence that pages
outside the Image are available. The five dynamic placements
remain unknown.

At 06:18:53, Android reported `sys.boot_completed=1` while the
card was still checking. Wait for `sm list-volumes public` to
report `public:179,65 mounted` before verifying data. At 06:19:46
all 1,969 original archived files matched SHA-256, as did all
1,985 files from the previous inventory including those originals.
Fourteen additions under `Android/` were separately archived and
verified, bringing the total to 1,999. The applet had no storage
driver. Android remained the default. No EFI services, kernel
entry or autonomous switch were tested.

### Thirty-eighth RAM boot, EL1 controls and BootInfo (2026-12-20 UTC)

On LEG9 commit `baaeb6d09` passed 68 SDCC model tests, seven
wrapper/QEMU checks and six tests each for `--handoff`, `--board-tree`,
`--scratch` and [`--boot-draft`](../../tools/nitrogen_probe/README.md#el1-control-bits-and-a-bootinfo-draft).
All four QEMU virt resets took 42.002 s on the generic path. Unicorn
exercised eight distinct combinations of M, C and I with the eight
CPU affinities, rejected unknown affinities and detected injected
version, map and cleanup failures.

The temporary draft image had SHA-256
`6c5427133a8edc5742be56ee56e6d6bdd32f7ade39fd776415df4d7bc5aaa28d`.
The USB guest recorded `START` at 06:29:24.930, `OKAY` at
06:29:25.073 and `SENT` at 06:29:25.075. Seven estimates from
Android uptime gave a median of 184.487 s (184.471 to 184.505,
maximum round trip 0.124 s). This fits the 180 s path with
SCTLR_EL1.M, C and I all clear, a boot CPU affinity in the
supplied tree and successful readback and clearing of the draft.
This is timing evidence. No register values or addresses were
exported. The applet changed no translation or cache controls.

The draft used the shared `BootInfo` layout with one CPU and only
the Image as loader data. There were no allocatable pages, heap,
kernel or services. On this revision the direct EL1 path in
`kernel/src/arch/aarch64/cpu.rs` skips EL2 setup and
`kernel/src/arch/aarch64/mmu.rs` sets translation parameters
and a root without setting SCTLR_EL1.M. Review the initial map
and transition with PRT before kernel entry. No pages outside
the loaded Image have been established as available.

At 06:33:06 ADB reported `sys.boot_completed=1` on nitrogen
V12.0.1.0.QEDMIXM and `public:179,65 mounted`. At 06:33:57 all
1,999 files from boot 37 matched by SHA-256, including the
original 1,969. Android remained the default.

### Thirty-ninth RAM boot, kernel placement (2026-12-20 UTC)

LEG9 compiled the unmodified AArch64 kernel with the pinned toolchain,
release, no features (kernel tree at f12bbf619). Its ELF SHA-256 was
`9f5ee1292ebc44e2b49acf28170db6d3a15f64b4012b9ae551e708ede5fb3f15`.
Four PT_LOAD segments occupy 623,440 bytes after zero filling. The
[placement probe](../../tools/nitrogen_probe/README.md#place-a-mind-kernel-without-executing-it)
at 60ec4682f ran seven host tests on LEG9. The first harness expected
an aligned store, but the compiler emitted eight byte stores per fixup
on this target. The corrected observer matched all 4,552 bytes of 569
fixups at each of two bases and every clearing store. The QEMU virt
rejection delay was 24.002 s.

The 232 KiB temporary image SHA-256 was
`dfa509693df1db3eb1b3711fcf050df327dacb2edd907e60889222c25fb2b0f3`.
Host START 06:46:37.264, ABL OKAY 06:46:37.408, guest SENT 06:46:37.410.
The seven estimates gave 18.451 s (18.434 to 18.469). This is closest
to the 12 s placement, readback and erase path plus Android restart.
It is about 2.1 s longer than that path plus the 38th restart overhead.
The digest and placement work precede the timer and were not separately
timed. This is indirect evidence. No kernel instructions were executed.

Android V12.0.1.0.QEDMIXM reported boot complete at 06:47:28. The
card was checking then, later mounted. All 1,999 paths and SHA-256
values matched the previous run at 06:48:22. The probe has no storage
driver. Android remains the normal boot path.

### Control experiment on QEMU virt, 2026-12-20 UTC

On LEG9 at 627b4f3d0, [test_virt_entry.py](../../tools/nitrogen_probe/test_virt_entry.py)
ran the same kernel ELF as boot 39 via a separate fixed-address
virtual loader. QEMU virt, one Cortex-A53, GICv3, virtualization off,
256 MiB, HVC. The serial log SHA-256 after Python text-mode reading was
`bfed880ae094968a11912a5d8443072cbabfb2a958aeb9fb2598f934bbc493d6`
including the final newline printed by the harness. It reports
ENTERED AT EL1, INIT STARTED, the busy fixture message, an unconfirmed
trial at five seconds and REBOOT VIA PSCI SYSTEM_RESET. QEMU exited.
There was no seed or storage. This validates the control experiment,
not booting the handset. The handset uses SMC and its own memory
layout. In particular, the virtual loader's addresses are not usable
as phone addresses.

### Fortieth RAM boot, temporary EL1 translation (2026-12-20 UTC)

On LEG9 cdb0ed29d, [test_translation.py](../../tools/nitrogen_probe/test_translation.py)
stopped the real payload at the timer via GDB on QEMU virt at EL1.
The first proposed test address collided with QEMU's own tree when
using the raw loader. With that corrected, 0x40480000 and 0x44280000
returned 12. A dirty workspace, two-block span and a removed test
mapping returned 24, 36 and 48. The workspace contents matched
in all five cases. The seven placement and six BootInfo tests and
the one-CPU control experiment passed again.

Image SHA-256
`bdb3b8ae673ae8b876d2e04838458cd1f69d77bd196eb4d48ec99ddf27dd9712`.
START 07:00:00.500, OKAY 07:00:00.638, SENT 07:00:00.640 UTC.
The median was 16.663 s (16.648 to 16.668). This fits the 12 s
path after checking three translations, a memory write and read,
restoring EL1 controls and clearing the test pages. Only the Image
was mapped, excluding its padding page. The table walk and mapped
data used non-cacheable memory. No timer interrupt or kernel entry
was attempted. At 07:00:49 Android reported boot complete with
the card still checking. After mount, all 1,999 hashes and paths
matched the previous run at 07:01:43.

### Forty-first RAM boot, GIC readiness (2026-12-20 UTC)

On LEG9 at 927e89ac2, [test_interrupt.py](../../tools/nitrogen_probe/test_interrupt.py)
passed 12 modeled cases. All controller pages were read-only and
the checks covered access sizes, addresses and stopping at the
region boundary without a Last indication. The 20 KiB image had SHA-256
`98cc0db560b6dccd90f3e91c05fc4c22720407c89df023c180ca8af4c86f6522`.

START 07:05:05.724, OKAY 07:05:05.862, SENT 07:05:05.864. The
median was 15.775 s (15.766 to 15.796). This is consistent with
the 12 s path for a boot CPU with affinity zero, CPU interface
feature and nonzero counter frequency, a distributor reporting
SPIs, a matching frame without the sleep flags and SRE enabled.
No GIC registers were written. No interrupt delivery was tested.
Android boot was complete by 07:05:56. After mount all 1,999 paths
and hashes matched at 07:06:50.

### Forty-second RAM boot, masked timer (2026-12-20 UTC)

On LEG9 9bc127273, QEMU EL1 at two load addresses passed the
[masked comparator check](../../tools/nitrogen_probe/README.md#virtual-timer-comparator)
and refused dirty scratch. The 24 KiB image SHA-256 was
`2fc3782c041d19d41ed710dc30359574b7250bc9bd1c3d40983f693e6d4d6988`.
START 07:08:52.935, OKAY 07:08:53.073, SENT 07:08:53.075.
Median 16.775 s (16.757 to 16.787), consistent with the 12 s
path after two masked intervals and restoration. This does not
test interrupt routing. Android boot complete at 07:09:41, card
checking then. All 1,999 paths and hashes matched at 07:10:39.

### Timer interrupt numbering

For another independent source check, U-Boot v2026.10, commit
5508406582f6f7120dce0c4b3059819a41788db2, carries BSD-3-Clause
[sdm636.dtsi](https://github.com/u-boot/u-boot/blob/5508406582f6f7120dce0c4b3059819a41788db2/dts/upstream/src/arm64/qcom/sdm636.dtsi)
including sdm660.dtsi and in turn
[sdm630.dtsi](https://github.com/u-boot/u-boot/blob/5508406582f6f7120dce0c4b3059819a41788db2/dts/upstream/src/arm64/qcom/sdm630.dtsi#L2791-L2795).
The third PPI number there is 3, consistent with the vendor tree.
The common reader adds 16, giving INTID 19. Do not carry over
QEMU virt's INTID 27 to this phone. The controller node at lines
2562–2573 agrees on a 1 MiB redistributor window with 128 KiB
stride. These descriptions do not establish actual delivery.

### Forty-third RAM boot, pending bit (2026-12-20 UTC)

On LEG9 8937619b6 passed eight modeled pending-line cases with
no controller writes. The 24 KiB image SHA-256 was
`61b3a710694b250e7e4d989a4ecd620ef7d92815d5141525b7e60a6aaeb61859`.
START 07:12:50.463, OKAY 07:12:50.601, SENT 07:12:50.603.
Median 137.816 s (137.803 to 137.828), consistent with the old
132 s path. No pending PPI was detected. This version did not
distinguish missing timer expiry from a missing GIC indication.
Android boot complete at 07:15:41, all 1,999 files matched at
07:16:34. The next probe uses the same absolute deadline method
as boot 42 and distinguishes the timer status and PPI enable bit.

### Forty-fourth RAM boot, expiry and enable state (2026-12-20 UTC)

On LEG9 ca8d91b5e passed 11 modeled cases with no GIC writes.
The 24 KiB temporary image SHA-256 was
`9102e0f1e02f31014f1446ef8d0882453882b2ed85916a2e71869a6769b84a35`.
START 07:19:48.988, OKAY 07:19:49.119, SENT 07:19:49.121.
Median 58.425 s (58.401 to 58.430), consistent with the 54 s
path. CNTV_CTL reported expiry but no pending PPI was visible in
64 reads. The INTID 19 enable bit read as zero. This does not
establish the cause. Android returned at 07:21:20, all 1,999
files matched at 07:22:14. On that Android boot at 07:21:50,
`adb shell "grep arch_timer /proc/interrupts"` reported nonzero
counts on all eight CPUs and `GICv3 19 Edge arch_timer`. Private
capture SHA-256 including line endings was
`8c12afad19ac3b14d307d652d3b083757a5e862771e547573075bfa8ec76f6f8`.
This is independent evidence for the line number under MIUI.

### Forty-fifth RAM boot, isolated enable attempt (2026-12-20 UTC)

On LEG9 a533121dd passed 14 modeled PPI tests plus 11 pending
and 12 identification cases. The 24 KiB image SHA-256 was
`a9d100c39905c098af9832df20173f94b6c0f4e025324d97358dc870ff1534a7`.
START 07:24:56.879, OKAY 07:24:57.021, SENT 07:24:57.023.
Median 82.458 s (82.450 to 82.485), consistent with the original
78 s path. Enabling only INTID 19 failed the RWP or readback
check. This path attempts the disable, checks initial enables,
inactive and not pending, and skips the timer. Android returned
by 07:26:55. All 1,999 card files matched at 07:27:48.
Do not infer that the GIC rejects the kernel sequence. That
sequence first configures the distributor and the groups.

### Forty-sixth RAM boot, distributor state (2026-12-20 UTC)

On LEG9 a test of the RWP timeout after a write crashed the host
Unicorn binding twice with the old model using nested memory writes.
No phone operation was attempted on the failing harness. Switching
the redistributor model to MMIO callbacks at 6acb86021 passed all
24 PPI cases twice and the 12 identification and 11 pending cases.

The 24 KiB image SHA-256 was
`6fefee7720661119fe1ec0e89795e64eb05bdfa7c033a3ae5d4d69625b23e2a8`.
START 07:31:56.937, OKAY 07:31:57.066, SENT 07:31:57.067.
Median 22.527 s (22.522 to 22.535), consistent with the 18 s
path. GICD_CTLR bits 31, 4 and 1:0 read clear in the probe's
EL1 view. No controller writes occurred on this path. In particular,
the affinity routing bit used in kernel/src/arch/aarch64/interrupts.rs
was clear. That could explain boot 45 but is not established as
the only cause. Android returned by 07:32:52. All 1,999 files
matched at 07:33:45.

### Forty-seventh RAM boot, banked baseline (2026-12-20 UTC)

On LEG9 b39795f79 passed 15 modeled banked cases and 47 other
GIC scenarios. The 24 KiB image SHA-256 was
`0ef239b5b0f2ebe1909a90671a9ba784522264e17422a20e37e4ff7bc9764520`.
START 07:35:06.430, OKAY 07:35:06.569, SENT 07:35:06.570.
Median 111.858 s (111.841 to 111.863), consistent with the
108 s early return for at least one PPI already pending through
GICD_ISPENDR0. This version did not distinguish which PPI.
No timer was armed on this path. Android returned by 07:37:29.
All 1,999 card files matched at 07:38:26.

### Forty-eighth RAM boot, timer pulses (2026-12-20 UTC)

On LEG9 c2eb4b9a8 passed 21 banked scenarios including a latched
pending bit and a changing baseline. The 24 KiB image SHA-256 was
`58e84f27be050f885261fe0bfa0711480a8c307ad19a94440f19f3ce172a3663`.
START 07:40:31.142, OKAY 07:40:31.282, SENT 07:40:31.283.
Median 15.611 s (15.599 to 15.614), consistent with the 12 s
path. In the initial distributor configuration, two successive
virtual timer expirations each changed only bit 19 of the banked
PPI mask and the baseline returned each time. The previous run
did not capture its original mask, so its other pending bits are
unknown. No GIC writes or CPU interrupt delivery in this probe.
Android returned by 07:41:19 and all 1,999 files matched at
07:42:13.

### Forty-ninth RAM boot, private single CPU tree (2026-12-20 UTC)

At 790646d78 the normal common/fdt.rs host parser saw eight CPU
affinities in the hardware description, only affinity zero in the
private tree and the same nine exclusions, GICv3, timer INTID 19
and SMC conduit in both. Six handoff tests passed, including
refusal of a re-enabled secondary, relocation to a second base,
corrupt draft, readback and erase checks and QEMU reset at
42.002 s with a foreign tree. The older kernel took every enabled affinity from
acpi::CPU_COUNT regardless of BootInfo.cpu_count. The test isolated
that behaviour. The new path limits CPU startup in the kernel.

The 24 KiB image SHA-256 was
`345437d9bc6db2237e4fa44f543a80e7ec3b0776f505ea1ed1997c95f1d3a711`.
START 07:43:01.429, OKAY 07:43:01.568, SENT 07:43:01.570.
Median 36.082 s (36.071 to 36.093), consistent with the 32 s
path through the eight-CPU firmware tree, private single-CPU
check, draft readback and erase, with the MMU and cache controls
off. There was no kernel jump. Android returned by 07:44:11.
All 1,999 files matched at 07:45:05.

### Kernel tree check on QEMU, 2026-12-20 UTC

On LEG9, a7a18a4cd, [test_kernel_tree.py](../../tools/nitrogen_probe/test_kernel_tree.py)
with the release ELF from boot 39 stopped twice at devicetree::init
under QEMU virt. GDB verified x0 = 0x48000000 and substituted the
full or private DTB at that address. The routine returned true both
times. In kernel RAM the readings were EL1, GIC version 3,
GICD 0x17a00000, GICR 0x17b00000, timer 19, UART and RTC zero,
SMC and PSCI enabled, CPU_COUNT 8 then 1. That kernel needed the reduced tree to limit startup to one CPU. Stop at the return to the caller,
before accessing those controllers. The combined host log SHA-256
was `f47e71b5b92fe692f1284f8ef9dc9045c5fab7bd1fd3dc9788389c6459d7242e`.
The separate full QEMU virt trial using the virtual DTB still
reached init and reset with the same serial digest as above.
No phone execution of the kernel is inferred from either check.

## RAM-only loader and first kernel test, 2026-12-22 UTC

The owner review in message 1db8208bd assigned 100005-PRT-0024 and
100005-KRN-0420/0421 to MOB. Review c78c45b25 on 2026-12-23 allowed a
single pre-IRQ reset after the two entry changes recorded below. Keep the default Android boot and all
partitions intact. The first test is the **milestone-reset** kernel alone.
It can request PSCI SYSTEM_RESET after 12 seconds once translation,
frames and vectors are ready. There is no guarantee of return if the
firmware refuses reset or control never reaches that point. A timed
return would be indirect evidence. A missing return can require the
power button. No screen, firmware variables, EFI RTC, peripheral driver
or removable boot is provided by this trial.

### What ran where

- LEG9, branch code 085f09c2a, boot handoff 54, QEMU 8.2.2.
  [Commands](../../tools/nitrogen_probe/README.md#ram-only-kernel-checks).
  Host android_info, fdt and boot_abi reported 6, 15 and 9 passes.
  The Image copies the validated FDT inside its own range (2 MiB cap).
  Its two memory descriptors cover loader data and the frame pool.
  The 16 MiB heap and 16 MiB frame pool lie wholly inside the 36,597,760
  bytes declared in the header. No other RAM is allocated.
- QEMU virt, EL1, MMU off at entry, HVC. With one and four CPUs in the
  tree the RAM fixture reached init with one CPU. The explicit SMP
  variant started four with both GICv3 and GICv2. A fixed reservation
  intersecting the Image was refused. The pre-IRQ return took 12.20 s.
  The separate timer build acknowledged the virtual board's PPI 27
  and returned in 18.20 s. Forcing a stuck GICD_CTLR.RWP reported
  0x80000050 in the disable wait. The ordinary error path stayed
  stopped for the 4 s observation. The timed error build reset after
  30.24 s. This does not test vector delivery or the phone's PPI 19.
- QEMU with GDB and the unmodified nitrogen-board.dts description at
  entry, SMC. Eight affinities parsed, one CPU online, GICD 0x17a00000,
  GICR 0x17b00000 and UART and RTC zero. The debugger stopped before
  SMC with SYSTEM_RESET in x0 after 12.13 s. No Qualcomm controller or
  firmware execution is inferred. Transcript SHA-256
  `101416af70f1583e3724dcf38306ea6f9e5f8c80c53e7af20973ed55f8e7329c`.
  The normal serial log SHA-256 was
  `94ab451ed0c0e415306e9fc833d11fe6fca3fdb1d6f3b08d8a930e3bc1151a3d`.
- Two local packages of the handset SMC front end and the same ELF
  matched. The ELF SHA-256 was
  `e28a05256c7cd7f3b1f5f612213e7f56df4d1f6c607561e51e7e13720458207d`.
  The 278,528-byte Android v0 package SHA-256 was
  `6014f1b8c18aabe6e4b917fa35811f1f1529dc1d12fa35870246d23a971cd89c`.
  Unpacked Image, appended 2,409-byte DTB, empty newc ramdisk, sizes
  and section identifier checked locally. No boot command sent.
- Android 34 x86_64 emulator, helper 110c07eeb. The version 1 to 2
  upgrade, preview, distinct confirmation, cancellation and one-use
  consumption passed. MIUI on the enrolled handset, ADB install -r of
  the same version 2 package. dumpsys reported versionCode=2 and
  sha256sum of the installed package matched
  `74f6f3dde324699c6d825c51062a2fd5053253115fd0c39f5c753895f6085f32`.
  The local identity, mounted card and USB transport preflight passed
  while Android remained active. The helper can approve one trial to a
  connected computer. It has no permission to reboot on its own.

### What initially failed

QEMU rewrote PSCI to HVC. The handset configuration checks now restore
the exact SMC tree at entry and stop at the instruction itself, since
the compiler can inline the reset routine. The overlap test originally
grew the padded DTB too far and hit the size limit first. With excess
padding removed it reaches the intended reservation refusal. The
initial RAM fixture could not observe memory usage. It now has the
observation capability and uses volatile mailbox writes. These changes
affect the harness, not the permissions of the installed Android app.

### Relocations and MIUI cancellation, 2026-12-22 UTC

On LEG9, 1d9de8b33, the same milestone-reset ELF and QEMU above,
`python3 -B tools/nitrogen_probe/test_ram_handset.py milestone-reset.elf`
reported the following. These are GDB-selected test addresses. ABL
placement on the device is still unknown.

| Image | FDT | Time to SMC |
|---|---|---|
| 0x40080000 | 0x48000000 | 12.06 s |
| 0x80080000 | 0x84000000 | 12.85 s |
| 0x80201000 | 0x84000000 | 12.90 s |

All three checked the ready frame pool, the single online CPU and
the reset call with all four DAIF mask bits set. Combined log SHA-256
`dc2fc8899e57fd953f74049f22f546493ba1472fec2f70a7a59d0941b5df8005`.
No safe-start marker can be written on this path. At 085f09c2a the
regular AArch64 UEFI build and the boot and fault containment group
and programs, shell and four CPUs group passed on x32-128 via Effector
using QEMU 8.2.2. These groups do not exercise phone hardware.

On MIUI V12.0.1.0.QEDMIXM with the verified version 2 APK, the
`content call` preview request returned armed. A different request
identifier returned absent. The matching request stayed waiting.
Cancel returned cancelled and the next take returned absent. No
approval, bootloader command or storage change was needed for this test.

### Checking the packaged handset trial, 2026-12-22 UTC

On LEG9, 518febb0f, the 278,528-byte v0 file above matched the
file staged in the USB transport guest. The four host cases in
`tools/nitrogen_probe/test_ram_package.py` passed, including rejection
of a different kernel, tree, altered header, ramdisk, padding, and
extra or truncated bytes. With the same milestone ELF,
`test_ram_handset.py milestone-reset.elf --package milestone54.img`
checked the wrapper against a fresh local build and used its extracted
Image and appended tree. QEMU stopped before SYSTEM_RESET at 12.06,
12.79 and 12.75 seconds in the address order above. All three runs
reported one CPU online, a ready pool, the SMC conduit and masked DAIF.
Log SHA-256
`e937124871a564579c4c38fb2c9c197842c6adf3b87bd6ccbeecd0ba92140047`.

At 085f09c2a, x32-128 through Effector also passed the regular
AArch64 groups for GICv2 with GICv2m, U-Boot, memory above 4 GiB,
16 CPUs, the USB image and tools. The wrapper test did not execute
ABL, start a second CPU on the phone or touch its card. The original
system remains the default.

### RAM placement and return controls, 2026-12-22 UTC

On LEG9 at 8bfbb2339 the command above with `--guard` checked
the same package (SHA-256 beginning 6014f1b8c18aabe6) under QEMU.
The three previous placements reached the kernel reset instruction
in 12.06, 12.79 and 12.77 s. With the tree at 0x80000000, an Image
at 0x83319000 ended exactly where the first WLAN reservation starts
(0x85600000). The kernel reached the reset instruction in 12.93 s.
Moving the start to 0x8331a000 made the last 4 KiB overlap the
reservation. Of the two GDB breakpoints at kernel entry and loader
reset, the latter fired first. No physical addresses were chosen
on the phone. Log SHA-256
`734ba17888fec3ad5618e6b0a801c76f42d7e51ddb18bb16ab87925079d270c2`.

At 6e713a560 all five host tests of
[the return observer](../../tools/nitrogen_probe/README.md#read-the-android-return-time)
passed. On the connected MIUI V12.0.1.0.QEDMIXM device the reader
took a baseline over ADB. A synthetic send event followed by seven
samples from the same running Android produced the expected refusal
`Android did not return on one new boot` (log SHA-256
`e9e96c059eab37d680686943ec53ef8fd76e313f7e87b321c88508924e8d86c7`).
No guest was sent in this check. A future new boot and a plausible
delay still require independent observation of the trial.

The ordinary AArch64 files and block store group at 085f09c2a
also completed successfully on x32-128 via Effector. It did not
exercise the phone's microSD controller.

### Initrd bounds on the RAM path, 2026-12-22 UTC

The earlier scratch probe checked `linux,initrd-start` and
`linux,initrd-end` separately from fixed reservations. The first
RAM front end only checked reservations. The v0 wrapper declares
a ramdisk address of 0x1000000 and the uncompressed test Image
is 36,597,760 bytes. These fields do not establish the addresses
used by ABL. No actual overlap on the handset was observed.

At 88a2c8349 the loader checks both endpoints in the supplied
tree before publishing the two-descriptor map. Either both are
absent or they must form a same-width pair of four- or eight-byte
addresses with the end strictly above the start. A half-open
range touching either boundary is allowed. Intersecting even
the final byte of the Image is refused. Nothing accesses the
ramdisk via the supplied addresses. Firmware placement of the
Image and initial entry stack remains a trust assumption.

On LEG9, eight android_info host cases (including the final byte,
partial bounds and duplicate chosen node), 15 FDT and nine boot ABI
cases passed. The four wrapper tests and two independent builds
passed. The new staged v0 file is 278,528 bytes, SHA-256
`1a17fd0e7be17582f20e754181ea1e5b6620eb66aa547f86a3d30f78294b3cf8`.
The earlier 6014f1b8 package was superseded before any handset launch.
The USB guest selected that hash for the handoff 54 checks. The transport
preflight returned `MILESTONE package and transport verified, Android active`.
No user approval was consumed and no restart was requested.

The same [QEMU commands](../../tools/nitrogen_probe/README.md#ram-only-kernel-checks)
with the new loader passed all nine raw cases including HVC return
at 12.08 s, tick acknowledgement at 18.10 s and forced timeout
return at 30.12 s (serial log SHA-256
`71a82f671f556ba18628e261edec56764d7a30a072726b8a38af0da2c312b9af`).
The packaged SMC check with `--guard` reached the pre-SMC breakpoint
at the four safe placements above in 12.06, 12.81, 12.77 and 12.80 s.
A one-page overlap stopped at loader reset again (GDB log SHA-256
`3ac9ab5acd6486eb94b67886e9670634566f86b897849f6e0222196c73d195c8`).
These are virtual tests. The review request for the new package is
786caa524 on internal-dev-messages.

### Card check before the first kernel jump, 2026-12-22 UTC

At 12:49:41, with MIUI V12.0.1.0.QEDMIXM still running, ADB
reported the same public microSD volume identifier as the backup.
Running `find . -type f -exec sha256sum {} +` at its mount returned
1,999 paths. Comparing the entire path-to-digest map with the record
after RAM probe 49 on 2026-12-20 at 07:45:05 gave zero new, missing
or changed paths. The local summary SHA-256 is
`68bb59512ac6306b035e2af64f534e10525382346dd6cb2d56b1fa3a4c77c4b2`.
The observation covers files accessible on that volume through ADB.
It says nothing about deleted data or private Android app storage.
No reboot or partition write was requested.

### Simulated firmware ramdisk placement, 2026-12-22 UTC

On 21c2057b7, the command below ran ten QEMU cases on the same
`1a17fd0e…` package as the USB guest. The command compares the
original image and tree before editing only a disposable copy of
the tree passed in x0.

```sh
python3 -B tools/nitrogen_probe/test_ram_handset.py "$out/milestone-reset.elf" \
  --package "$out/bounds/milestone54.img" --guard --initrd-guard
```

The three original placements and the two WLAN boundary checks
passed. In the five new cases the Image was at 0x80201000. With
the 4 KiB ramdisk just beyond the Image, both 32-bit and 64-bit
bounds reached the pre-IRQ milestone, stopping before SMC at
13.56 and 13.00 seconds of host time respectively. Starting the
ramdisk one byte earlier in either encoding reached loader reset
before kernel entry. So did omitting the 64-bit end. The log SHA-256
is `225108ea289f132d3faadb9eb83f794dd3c82a5ff85bdc75cdbdb540082f8fda`.
All four package tests passed. These synthetic inputs do not establish
the device's actual placement or its ability to return from MIND.

### Handoff 55 before interrupts, 2026-12-23 UTC

PRT/KRN review c78c45b25 identified two gaps in the earlier test.
An exclusive operation on an allocator lock could run before Normal
memory was established on the phone. Uncached writes by the loader
could also leave a stale cache line visible after the transition.
Neither failure was observed on hardware. On the branch at f1475f617
the entry code establishes the early map before taking kernel locks,
invalidates the Image after relocation and fills every BootInfo field.
The Image must arrive clean to the point of coherency. This does not
authorize the interrupt test on the handset.

On LEG9, offline inspection with `dtc -I dtb -O dts` and a count of
`reg` tuples by the parent cell widths found no raw interval intersecting
[0x40000000, 0x80000000) in the selected MIUI tree (662 tuples, SHA-256
`549885ab06856cd63c4717b85f77bf08eab1544f6898924a158905ebd273a9ad`)
or the minimal appended tree (20 tuples, SHA-256
`e740b8293726e9db0111502b36b45633c26479ed23fb456b65047c6ef304d805`).
The counts include non-device nodes. The Android shell could not read
the live FDT. This inventory cannot exclude undocumented mappings.

The nine boot ABI, nine android_info and fifteen FDT host cases passed,
as did the six return observer and four packaging tests. Two builds
produced the same 278,528-byte Android v0 payload, SHA-256
`f952b03b005b5880da4fd4d38c5fc2df8a71f331df007a15dab1853bd174fd09`.
The [RAM tests](../../tools/nitrogen_probe/README.md#ram-only-kernel-checks)
on LEG9 QEMU 8.2.2 gave these results.

- All nine raw cases passed. The pre-IRQ, timer and stuck-return paths
  took 12.64, 18.85 and 30.44 seconds of host time. The forced ordinary
  GIC timeout reached panic and PSCI fallback in 0.83 s. An initial
  check wrongly treated `INIT STARTED` as execution. The kernel queues
  init before controller setup. The corrected check requires the panic
  and forbids the RAM task's own marker. Log SHA-256
  `001f47831952a594fa4d13cd48df309d917baf259a741ec7c53faa8ad5089986`.
- With `--package`, `--guard` and `--initrd-guard`, six safe cases
  reached the breakpoint before SMC. The WLAN overlap, both one-byte
  initrd overlaps and the missing end triggered reset before entry.
  Log SHA-256
  `0494a57721b52c9b7ad0acbb24666f259ce62db0acf0814adf4545441a96c774`.
- The virt entry control reached trial expiry and PSCI reset. Log SHA-256
  `2328178f16130e0cb02e2739835d0ef08096a316b3cd7f327e78dad9f25fd436`.
  These virtual runs cannot establish physical cache behaviour.

The handset preflight compared each mounted public microSD file by
relative path and SHA-256. All 1,999 previous files matched. Nine new
Android/data files (1,210,328 bytes) were copied and checked separately.
The resulting 2,008-file comparison summary has SHA-256
`eea574a62fec6fd23a913712e1c7b8423c720e0283c5dd3870647b2bf1fbc2fe`.
The first application request timed out while Android showed the lock
screen. No bootloader command followed that request.

### Physical return from the pre-IRQ package, 2026-12-23 UTC

On the same MIUI handset and USB 2 hub, the unlocked MIND Core
launcher at 18:33 UTC requested one operation. The operator confirmed
it locally. The host window check at edb5abda8 had rejected the
keyguard. The nine host launcher tests passed. The isolated FASTBOOT
guest identified nitrogen, sent the 278,528-byte package above with
`fastboot boot` and received OKAY for both transfer and boot. Its
`GUEST SENT` time was 18:34:10.242 UTC. Guest log SHA-256
`fd92d86f506b28377343fef6e2f0815cd6548cb2a2a08d30273e407540aea404`.

MIUI appeared on the external camera. Android returned automatically
on one new boot. The [observer](../../tools/nitrogen_probe/README.md#read-the-android-return-time)
measured a median 16.371 s to the estimated Android kernel start
(16.346–16.411 s over seven samples, maximum ADB round trip 0.410 s).
Both boot reason properties read `bootloader`. Result SHA-256
`498d691ff328cb7c4f0e46847b39a2c686b380bf5f5ef5f314502e6feb534077`.

This interval is consistent with the 12 s pre-IRQ delay plus a
firmware restart. The camera saw MIUI after the return. No trace
identifies the instruction that reset the device. An intervening
watchdog or another path with similar timing cannot be excluded.
This trial provides no evidence of GIC setup, timer delivery, init
execution, a MIND desktop or native microSD access on nitrogen.

After Android remounted its public card volume, the same ADB
`find . -type f -exec sha256sum {} +` comparison found 2,008 files,
zero added, missing or changed. Summary SHA-256
`a672ec2f463266b9f8466ddd8151b2ddbfccac8b40681b017e4aab65e64d2775`.
The comparison covers accessible file contents and paths only.
No partition was flashed. Android remains the default. The next step was separately reviewed in c24efa98e.

### Timer return criteria recorded before the physical trial, 2026-12-23 UTC

PRT and KRN reviewed the first return in c24efa98e and allowed one
RAM-only timer run. The kernel at f1475f617 with `milestone-gic` and the
unchanged SMC front end produced two identical Android v0 packages,
278,528 bytes, SHA-256
`34d953a1bb9f3efb792e88fedc69964975fe8111b89192a00f191d1a555e88f1`.
The competing explanations below use the same GUEST SENT to Android
kernel start observer. Earlier 24 s and 18 s controls returned in
28.143 s and 22.527 s. Allow 4.1–4.6 s for firmware.

| Kernel delay | Observed path if timing agrees | Expected interval in seconds |
|---|---|---|
| 18 s | Timer PPI acknowledged by polling | 22.1–22.6 |
| 24 s | No tick in 100 ms | 28.1–28.6 |
| 30 s | GICD disable wait | 34.1–34.6 |
| 36 s | GICD ARE_NS RWP wait | 40.1–40.6 |
| 42 s | GICD ARE_NS readback | 46.1–46.6 |
| 48 s | GICD group enable wait | 52.1–52.6 |
| 54 s | GICR_WAKER | 58.1–58.6 |
| 60 s | GICR_ISENABLER0 readback | 64.1–64.6 |

Another return near 16.4 s calls the pre-IRQ timing inference into
question. Keep any other result unexplained. Never round to the nearest
interval. After 90 s without a return, record a hang and recover with
Power. No retry. The CPU polls while interrupts are masked. This cannot
establish vector delivery, execution of init or operation of another CPU.

### Handset package checks, 2026-12-23 UTC

The APK from 82159feb8 (version 3, SHA-256
`af38d2990d7e0a0e2641e2c83a9967bf940e5b7498438fa8169b523edd950478`)
was installed through ADB. All 11 cases in
`tools/nitrogen_probe/once/test_confirm.py` passed. Only a phone
confirmation for the chosen mode admits that trial. The renewed card
inventory still matched all 2,008 public files.

On LEG9 the packaged pre-IRQ and timer Images were checked with
`test_ram_handset.py --package IMAGE --guard --initrd-guard`, adding
`--timer` only to the second run. Test cec45967c wrongly read x0
as an argument on the single-delay build. At offset 0x46c5c its ELF
loads 12 into w8 directly. The observed x0 value 80 was unrelated.
At 4a4e40c56 both runs time the actual interval between reaching the
milestone function and reaching the reset instruction. The timer
test also checks the delay argument and the tick counter.

- Pre-IRQ, 10 cases, log SHA-256
  `c52e9f62351f1cef2d89985c828fa646e9d3f088a41c57e0bfaf5283b1150eb8`.
- Timer, 11 cases, log SHA-256
  `e5342350ebe57518dc35bf3c5297331da8252ee4613bac6f29a7e17aece1d2b9`.
  Six admitted cases waited 18.003–18.011 s. One wait with RWP held
  high selected 30 s with no tick. Four invalid layouts stopped at
  the loader before kernel entry.

At the start of interrupt setup GDB replaces the verified board's
distributor and redistributor addresses and PPI 19 with virt's
addresses and PPI 27. The negative case substitutes a fixed busy
bit in guest RAM for the first distributor read. No evidence of
a physical timer acknowledgement follows from this simulation.

### Physical timer return on nitrogen, 2026-12-23 UTC

On LEG9 the USB/IP list in the transport preflight initially returned
`no exportable devices found`. The unrelated POCO was unplugged and
the Mi Max 3 was still in Android, with only its FASTBOOT identity
bound. A valid empty list is possible. The check accepted the exact
empty-list response from the configured server as well as an export
listing. A timeout or an error still stops the run. The actual attach,
serial, product, unlock, package and owner checks were unchanged.

The owner confirmed the timer action in the Android app. The USB 2.0
hub and guest matched the bound FASTBOOT device on 11-4. The guest
reported `nitrogen`, unlocked, and one successful RAM boot. The
278,528-byte image matched the preflight digest above. No partition
was flashed. GUEST SENT was at 20:12:11.047 UTC. The camera saw MIUI
at about +38 s. Android reported a new boot and `sys.boot_completed=1`
by 20:13:05 UTC. Both Android and firmware reasons read `bootloader`.

Seven observations estimated Android kernel start **22.394 s** after
GUEST SENT (range 22.376–22.432 s, maximum round trip 0.412 s).
This falls within the predeclared 22.1–22.6 s interval for the
polling path that acknowledges PPI 19 with interrupts masked. The
other paths and the 16.371 s pre-IRQ return have different timings.
This is indirect evidence. No register trace identified the reset
site. Vector delivery, a second CPU, a task, the display and native
microSD access were outside this test.

Two post-return ADB inventories of the public card found all 2,008
original paths with matching SHA-256. Both strict comparisons failed
on additions only. Two new files under `Android/` with suffix `.temp`
had the SHA-256 of zero bytes. Their writer was not established. They
were left in place. The comparison does not cover other partitions.

| Private evidence on LEG9 | SHA-256 |
|---|---|
| Guest timer log | `c4b25b23f09e57f02b8e9aef37cf65f46edd41009e689a473b0756550c2a93a1` |
| Observer summary | `6512417e79f32392161de3b768812dac521a0ae376c33156ca933d4f195bf38d` |
| Each public-file count summary | `47fdc5c493a6732c06b316f9670a74e4f64545a380b18595bd59dc34c5cb2202` |

### Firmware state and the first IRQ vector on nitrogen, 2026-12-24 UTC

This is a RAM trial before scheduling. The earlier phone return timed
a polled interrupt. It did not exercise exception entry or a second
acknowledgement. PRT and KRN reviewed the vector probe in 271ce9704.
A loader can leave the EL1 stack selector, the GICv3 end-of-interrupt
mode or other private enables in a state the normal QEMU boot does
not exercise.

On LEG9, build the normal and milestone-vector targets as in
[the probe instructions](../../tools/nitrogen_probe/README.md#timer-irqs-before-scheduling-100005-krn-0421).
Both wrapped images below contain the original handset tree. The test
checks those bytes before relocating the load in the VM. At controller
entry it checks GICv3, GICD 0x17a00000, GICR 0x17b00000 and INTID 19
before substituting virt's addresses and INTID 27. One CPU runs. The
guest stops before the reset SMC. These runs do not exercise the actual
handset interrupt controller.

- The original package at 415093434 passed 14 QEMU checks with ordinary
  firmware state. SHA-256 of package and test log, respectively,
  `5b6ddad9ac4edb8da31f4b3ebd4d66acb6140ea001cd6b6ce5f57114daf0ec80`
  and `1dab2a9bbd02031eda842a2778c01eda2022846950bfcba4f8420cf53551cc80`.
- At d32731168, entry from EL1 preserves the caller's SP while selecting
  SP_EL1. GICv3 masks private interrupts other than the required SGIs
  and timer, waits on GICR_CTLR.RWP before writing IGROUPR0 and selects
  combined priority drop and deactivation. The budget recount at
  3ef362aba adds six privileged lines. Two local wraps of the revised
  kernel produced the same 172032 bytes from the 36368384-byte Image.
- The early debugger control using a register write did not reliably
  stop the timer. Step guest instructions, check their effect, restore
  the original instruction, PC and scratch registers. A persistent
  breakpoint at interrupts::init stopped two controls again before
  the guest initialized its GIC. The one-shot breakpoint at 57057e574
  replaces it. The comparison below uses only the corrected harness.

| State injected separately with IRQs masked | Old package | Corrected package |
|---|---|---|
| SP_EL0 selected at Image entry | No return within 38 s | 15.006 s |
| ICC_CTLR_EL1.EOImode set before init | 21.007 s, partial return branch | 15.006 s |
| PPI 30 enabled and physical timer already expired | No return within 38 s | 15.006 s |

Both timeouts reached the vector probe. Their end state beyond the
deadline is unknown. A delay of 15 s requires ten separate observations
by the resumed loop. All 17 checks passed on the corrected package
with `--vector --guard --initrd-guard`. They include three placements,
the three inherited states, a stalled distributor (30.003 s), no tick
(24.019 s), a single tick (21.024 s), an undefined instruction
(66.006 s), both sides of the WLAN bound and five initrd bounds.
All four invalid placements reset before entering the kernel.
The valid paths stopped with DAIF masked. SHA-256 on LEG9

- New v0 package `b1ec184f0c2a15f273fd99c9eb68fae9788661f1cdb19e60cc434f9f887d7b15`
- Test log `f680e262c1b1f2832c7250976b5fdcf394676e2ac63b1823324720bf343df953`
- Installed Android launcher v4 `512d066ebe26134241360fec8aa6424df9134ada6e614624046c076e3199b650`

PRT and KRN agreed in 666fc950b to one owner-confirmed RAM run of
the new hash. The v4 application requires the distinct vector action
in the foreground. The checked bench transport still starts in Android.
No flash or change to its default boot is part of the trial.

Before the physical run, compare seven samples of Android return time
against the following fixed windows. All times are seconds after the
guest reports SENT, with the same indirect timing method as above.
Windows in the GIC row apply individually to the six delays, not to
the gaps between them. An out-of-window result is unexplained.

| Return | Interpretation |
|---|---|
| 19.1–19.6 | Ten returns through the vector |
| 25.1–25.6 | One to nine returns |
| 28.1–28.6 | No returns |
| 30, 36, 42, 48, 54 or 60 plus 4.1–4.6 | GIC wait, including redistributor disable RWP at 60 |
| 70.1–71.6 | Other exception, timed from the exception itself |
| None in 100 s | Recover with Power, no second attempt |

### Physical vector trial on nitrogen, 2026-12-24 UTC

The owner confirmed the v4 launcher in the foreground. The guest sent
the reviewed b1ec184f image at 04:26:12.449 UTC. Android returned on
its own and reported a new boot ID and completion by 04:27:11 UTC.
Both boot reasons were `bootloader`. The seven samples from
`return_timing.py` gave a median of 19.611 s, range 19.582 to 19.632,
maximum ADB round trip 0.437 s. The median exceeded 19.6 by 0.011 s.
This result is **unexplained** under the original windows. Even though
the other programmed delays are at least 21 s, there is no measured
reset site. An independent reset cannot be ruled out.

An initial comparison against the older 1,999-file list found 11
additional files, none missing or changed. A second full read used
the latest pre-trial inventory of 2,008 files and the two previously
observed empty temporary files. The names and SHA-256 of all 2,010
public card files matched exactly. This says nothing about raw sectors
or private Android storage. No card write or flash command was issued.

| Private evidence on LEG9 | SHA-256 |
|---|---|
| Guest boot log | `4a30dbc587b2319b924115fe6485d20160e6158b656e0e825241192983c6dcc9` |
| Timing summary | `d8b082a57e617682f80e224cc4ee95fab5f4633b8c9e42120772897e2f60aab6` |
| File counts against the timer inventory | `5ddb277e8a4e1ecea2355cc80d3c2bf1df108c00f1630b032f1fa1b1a62a00fc` |

### Shifted vector control, fixed before a second package

In 193046cdc, PRT and KRN reported restart offsets from 3.611 to
5.816 s over 25 earlier observations. Some include time spent by
the probe before starting its delay. The new check changes only
the ten-return delay from 15 to 27 s. Match the median of seven
samples to these windows in seconds after SENT for this new image.

| Window | Interpretation |
|---|---|
| 24.5–26.9 | One to nine returns |
| 27.5–29.9 | Zero returns |
| 30.5–32.9 | Ten returns |
| 33.5–35.9 plus 0, 6, 12, 18, 24 or 30 | GIC wait |
| 69.5–72.9 | Other exception |
| Near 19.6 | Earlier than every programmed delay, investigate an independent reset |
| Other | Unexplained |
| No return within 100 s | Power recovery, no repeat |

One foreground-confirmed RAM run requires the exact wrapped package
to pass all 17 checks, the one-line kernel diff against 57057e574
and publication of the two hashes to PRT and KRN first.

### Shifted vector control on nitrogen (2026-12-24 UTC)

On 7e161518c the guest sent the RAM image once at 04:41:33.092 UTC,
after the maintainer confirmed in Android. The earlier unconfirmed
window expired without a jump. The same package passed all 17 QEMU
cases. Hashes were sent before the run in 8e7ed6040, reviewed in
a670c20a4. The handset returned without assistance. ADB reported a
new boot ID and both boot reasons were `bootloader`.

Seven estimates from `return_timing.py` gave **31.350 s** (31.321 to
31.362 s, maximum round trip 0.437 s). The median lies in the agreed
30.5 to 32.9 s window. Moving the ten-return delay by 12 s moved
the median by 11.739 s. This is indirect evidence of ten timer
interrupts and returns on this payload. The first result remains
outside its original window. No EL0 task, storage or display was
tested by this probe. Android remains the default. Rechecking the
public card inventory by path and SHA-256 found all 2,010 files,
zero added, missing or changed.

SHA-256 for this run, reported to PRT and KRN in 8aa0fbd59

- Package `ad1e9e25b4115cdd0a54d1b1ea3c21307f884fe6fce55c74650ad29ae95226ab`
- QEMU cases `70dc6081d015e7ff447025687d22a8b2ce49f9b4fe25e0f873322ef6b140d02d`
- Transport `27b0996c7f699bf05beaf3a368c620e5c55d5174accd75586e6a2e71a092507b`
- Timing `bcd8cda62b24b7b6fd0e9758f65259abab359fcd61867a6c8a113b4d7276235e`

### First RAM task on the emulated handset (2026-12-24 UTC)

On LEG9 the 425,984-byte Android v0 package from ada7e1ae8
reproduced byte for byte. The [RAM controls](../../tools/nitrogen_probe/README.md#first-el0-task-on-nitrogen-100005-mob-0083)
used this package in QEMU. They stopped before the reset SMC.
Twenty cases passed in three batches, including placement, both
initrd cell widths, boundary rejection and inherited CPU state.
One CPU entered EL0. The task read STAT, checked the two 16 MiB
regions and a growing tick, then checked 100 waits of 100 ms and
the remaining waits against CLOCK and the raw counter. No persistent
slot was written. The trial deadline was 57 s.

The fixed windows below are seconds measured from guest SENT to
the estimated Android boot origin on the handset, per PRT and KRN
a670c20a4 and 5b7fee913. They are distinct from the emulator's
debugger measurements. Other results are unexplained. Never adjust
a window after a run.

| Condition | Draft QEMU seconds | Fixed handset window |
|---|---:|---:|
| Forced GIC wait failure or EL0 undefined instruction | 0.015 or 0.009 | 3.5 to 8 |
| Invalid STAT memory figure | 33.022 | 36.5 to 38.9 |
| Checked waits through restart request | 39.030 | 42.5 to 44.9 |
| No tick before the first sleep | 45.060 | 48.5 to 50.9 |
| WAIT shortened to 1 ms | 51.026 | 54.5 to 56.9 |
| REBOOT refused, trial restart | 57.024 | 60.5 to 62.9 |
| Timer PPI disabled after the first WAIT | Still in idle at 100.10 | Power recovery at 100 |

The last control demonstrates a limit of the timer-backed restart.
After PPI 27 was disabled with readback, execution reached a second
WAIT and an unmasked EL1 WFI. Neither the wake breakpoint nor the
reset breakpoints fired. There is no independent watchdog here.

SHA-256 for the draft

- Package `e01bc6a8e777261eadde883593ed1d7303a3b6e5f6d04b5a7fd2fbbb0c79a38f`
- QEMU logs `d783d56be719771dd4d3481eb591f45aa9560cbec01c7ed4d950a4b56d1a163f`
- Launcher v5 at 29734baeb `3fc7d7e48f7d988bfbaf2986c18d9c8fe658582041d392e0d2535c86a566e3c5`

PRT and KRN accepted this draft for development. A physical attempt
requires main after 000-KRN-0431, then tested 000-KRN-0436, a new
package with all controls, review of that hash and an on-screen
confirmation. The draft has no clearance to run on the handset.

### Round 260 RAM init candidate (2026-12-25 UTC)

At 87e8f5693, including 2fd2bf8b1, the ordinary kernel and RAM
task use handoff 57 and syscall ABI 57. On LEG9, packing the
487,424-byte Android v0 image twice gave identical bytes. The
launcher installed over v4 with the same signer is v5 from the
draft above. The transport check ended in Android before arming a
button. The package has no storage driver or slot confirmation.

The 20 cases in `tools/nitrogen_probe/test_ram_init.py` ran on
this exact package in QEMU with one CPU. In CASES order, the first
five WAIT intervals were 39.015, 33.010, 45.026, 51.015 and 57.013 s.
Forced kernel panic and an undefined instruction in EL0 took the
short failure path. With PPI 27 disabled after the first WAIT, WFI
still had not returned after 100.02 s. The placement, inherited CPU
state and initrd cases passed. The package, timing and Android
launcher suites passed 4, 6 and 13 tests respectively.

| Local evidence | SHA-256 |
|---|---|
| Kernel ELF | `d6f7d0cf181525977ec322a3ee160d8027546cf5c4fe38e20adcbc042e886720` |
| Android v0 package | `6dac28f41a16ce6d47dcbc017b9c706a7c8e13fce70c39efef2f58903e510bcd` |
| Emulator logs concatenated in CASES order | `3c493d3094d71b6e29399789bf323f821ff52609551af644e5e108b043cd97a3` |

PRT and KRN authorized one attempt for exactly this package in
34d5dccac and reproduced it byte for byte in 4f70ddf02. The absolute
path compiled into the Image matters. The LEG9 build used
`$HOME/mind-wt/mi-vector27/tools/nitrogen_probe/ram_init.rs`.
A build in a different directory matched the kernel ELF and the
package size but its package digest differed.

Before the run (7a85f6a88), retain the original UTC timing windows.
The primary observation uses the median of seven host UTC midpoints
minus Android uptime minus the UTC guest SENT time. The normal return
window is 42.5 to 44.9 s. Separately record CLOCK_MONOTONIC_RAW when
the single SENT line appears and around the same seven queries. Keep
the polling interval and both results. Reject a late or duplicated
SENT marker, a host reboot or inconsistent samples. A disagreement
across a window boundary is unexplained. Do not assign a result from
the secondary clock. See LNK 964eec5f9 on clock steps on LEG9.

The preflight matched all 2,008 original public card files by path
and SHA-256. Relative to the preceding 2,010-file inventory, two
empty Android temporary files were gone and 55 Android files had
appeared before this trial. No changed hash among common names.
The new 2,063-file inventory stays private.

### Physical RAM init return (2026-12-25 UTC)

The owner tapped the v5 foreground prompt. The guest reported one
SENT at 15:44:58.073 UTC for the 6dac28f4 package above. Android
V12.0.1.0.QEDMIXM came back by 15:46:21 UTC. Seven consecutive
`return_timing.py` queries reported one new boot ID, completed boot
and `bootloader` for both reasons. No power recovery or second attempt.

| Reference | Median (s) | Range (s) | Largest query RTT (s) |
|---|---:|---:|---:|
| Guest SENT, host UTC | 44.808 | 44.780–44.869 | 0.393 |
| SENT observation, host CLOCK_MONOTONIC_RAW | 43.406 | 43.374–43.444 | 0.409 |

The two measures used the same samples. The observation bracket
was 5.538 ms. Elapsed UTC minus raw time varied from 1.355 to
1.443 s. The UTC median is only 92 ms below the predeclared upper
bound. Both clocks fall inside the original 42.5–44.9 s interval.
The result is consistent with a one-CPU MIND kernel entering EL0,
checking the timer across 39 s of waits and requesting restart.
This is a timing inference. A different reset with the same delay
cannot be excluded. There was no display trace or storage driver
in this image. No conclusion for other CPUs or for autonomous boot.

Android mounted the same public volume. A repeat of the read-only
`find . -type f -exec sha256sum {} +` inventory on the card found
all 2,063 paths and hashes unchanged, including the original 2,008.
The Android installation remained bootable. No MIND image was
written to internal storage or the card in this trial.

- Private guest log SHA-256 `51eec03e58af9fce5a53c59e57193cb6abbc18254c2f12212383e57012b48da8`
- Paired timing JSON SHA-256 `3c95f8ad67bf401da4d799efa1331899932dc3330ed4f57e12f5f1df3b389212`
- Report to PRT and KRN on internal-dev-messages, c416003b6.

After return, `wm size`, `wm density` and `dumpsys display`
reported 1080 × 2160, 440 dpi and one 60 Hz mode in Android.
`dumpsys SurfaceFlinger --display-id` returned no identification
data. The ADB shell could see the fb0 symlink but access to
`/sys/class/graphics/fb0/name` was denied. These observations do
not identify an inherited plane, format, stride or physical address
at MIND entry. Do not write into the display reservation on that
basis.

PRT and KRN accepted this indirect observation in 03331fe3f.
For subsequent trials use CLOCK_MONOTONIC_RAW as the primary
clock and UTC as the cross-check. Keep the same delay plus
3.5 to 5.9 s windows. The recorded 2026-12-24 and 2026-12-25
results retain their original primary clock.

The [v2 host observer](../../tools/nitrogen_probe/README.md#read-the-android-return-time)
pairs seven uptime readings across both clocks. A synthetic 1.4 s
wall-clock shift between send and return gives a raw median of
43.395 s and UTC 44.800 s with a 5 ms polling bracket
(`python3 -B tools/nitrogen_probe/test_return_timing.py`). This is a
host fixture for the next observation, not another handset run.

### Previous console on stock Android, 2026-12-25

[100005-PRT-0025](../../issues/100005-PRT-0025-a-log-that-outlives-the-restart-on-nitrogen.md).
On the same nitrogen V12.0.1.0.QEDMIXM boot that followed the 39 s
trial, ADB shell returned the following without elevated privileges.

| Check | Observation |
|---|---|
| `ls -1 /proc/device-tree/reserved-memory` | 14 names as in the selected tree above (SHA-256 `549885ab…`). No ramoops node. The 1 MiB `buffer_region@94e00000` is a removed DMA pool, not evidence for the console. |
| `ls -l /sys/bus/platform/drivers/ramoops/ramoops.0` | Bound to `devices/platform/ramoops.0`, no `of_node` there. |
| `grep pstore /proc/mounts` and `ls /sys/fs/pstore` | Mounted, listing denied. `/proc/last_kmsg` was absent. |
| `cat /proc/cmdline` and `cat /sys/module/ramoops/parameters/mem_size` | Neither readable by this shell. |

The stock boot image (SHA-256
`12430f5771edfc9c9bc89ee84e53db6ff1cd56fac7f6be8c782e996d37430f14`)
does not name ramoops in its Android header. Inflate the first kernel
gzip member (Image SHA-256
`ec11d9330ada208038d4682063ae23900b049f47ad10bd5e69cb8f3dd0d8034c`,
Linux 4.4.192-perf-g6859189), then the gzip data between the IKCONFIG
markers `IKCFG_ST` and `IKCFG_ED`. The embedded command line has
`ramoops_memreserve=4M` with `CONFIG_CMDLINE_EXTEND=y`. PSTORE,
PSTORE_CONSOLE, PSTORE_PMSG and PSTORE_RAM are built in.

The [MiCode implementation](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/dc8e417a8d54d8c0893f19b97fb448d2a72b058d/fs/pstore/ram.c#L781-L822)
(Linux, GPL-2.0) registers a platform device in code. Its parameter
handler would reserve 4 MiB at 0xb0000000, split equally between the
console and pmsg at 0xb0200000, with zero ECC. This explains how a
bound driver could coexist with no node. It does not establish the
address on the running handset or survival over a reset.

The owner allowed one local `adb -s "$serial" bugreport "$private/one.zip"`
at 17:12 UTC. Comparing the hash of `/proc/sys/kernel/random/boot_id`
before and after matched the saved Android return. There was no
LAST KMSG section heading in the main text in the checked formats.
The ZIP directory contained exactly one separate previous-console
name matching last_kmsg or console-ramoops with an optional numeric
suffix. The checker missed the standalone member, and both the local
copy and the handset's matching archive and dumpstate log were deleted
without reading its contents. File metadata alone cannot establish
that the console has bytes, which boot they belong to, or the physical
layout. Do not infer that RAM was cleared. A later check must handle
a standalone member before looking for an inline section. No private
report or console bytes are retained. No address is enabled for writing.

For a future authorized console, compare the early reservation with
the driver attachment in the same member. The cited Xiaomi source at
lines 781–813 logs the base and total size, then the record and ftrace
sizes. Its static platform data leaves those two sizes zero. The
attachment at lines 694–696 supplies the ECC values. The offline
reader records whether these observations agree in order. Missing
early text, duplicate records and conflicting values cannot establish
agreement. These are source expectations and synthetic cases only.

The 2026-12-26 synthetic checks in
`python3 -B tools/nitrogen_probe/test_previous_console.py` include a
reservation followed by another Linux banner before the attachment.
The earlier reader could match those lines across the boundary. Compare
`stock_sequence`, `kernel_banners` and `uptime_regressions` in addition
to the isolated attachment. The stock sequence is a conservative host
filter. Neither an unstamped gap nor a matching banner identifies a
specific physical boot. No new handset report was collected.

### Boot display cross-check, 2026-12-25

On the stock nitrogen tree at index 56 (SHA-256 `549885ab…` above),
use `fdtget -tx selected.dtb NODE PROPERTY`. Paths starting with
`MDP` below are relative to `/soc/qcom,mdss_mdp@c900000`.

| Node | Property | Hex cells |
|---|---|---|
| `/soc/qcom,mdss_dsi@0/qcom,mdss_dsi_ctrl0@c994000` | `qcom,dsi-pref-prim-pan` | 281 |
| `MDP/qcom,mdss_dsi_tianma_fhd_ili7807d_video` | `phandle` | 281 |
| Same panel | `qcom,mdss-dsi-panel-width`, `-height`, `-framerate` and `qcom,mdss-dsi-bpp` | 438, 870, 3c, 18 |
| `MDP/qcom,mdss_fb_primary/qcom,cont-splash-memory` | `linux,contiguous-region` | 266 |
| `/reserved-memory/splash_region@9d400000` | `phandle`, `reg` | 266, 0 9d400000 0 23ff000 |
| MDP | `reg` | c900000 90000 c9b0000 1040 |
| MDP | `qcom,mdss-pipe-vig-off`, `qcom,mdss-pipe-dma-off` | 5000 7000, 25000 27000 29000 |

`fdtget -l selected.dtb /chosen` returned no children. The only
properties listed by `-p` were `stdout-path` and `bootargs`.
The preferred mode matches the Android dimensions and refresh rate.
The panel's 24 bits per pixel do not specify the boot buffer's
storage format, pitch, active pipe, clock state or address translation.

In the same Android boot after the 39 s trial, read-only shell tests
saw the controller, splash and continuous-memory directories under
`/proc/device-tree`. Reads of the twelve properties above were
unavailable. Even `stat` returned permission denied for the preferred
panel and splash range, and for `stride`, `bits_per_pixel` and
`virtual_size` under `/sys/class/graphics/fb0`. The local aggregate
comparison has SHA-256
`aaf1ce7e008d3b2648988f539feace52d3fd80e29b1c38fb744c41704ffc7e57`.
No MMIO, display memory write, reboot or new Android report was used.
A future probe needs evidence from the live handoff before using a
plane. Keep the clock and overlap checks in 100005-PRT-0025.
