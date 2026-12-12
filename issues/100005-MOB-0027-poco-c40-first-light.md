# 100005-MOB-0027 — The POCO C40 (JLQ JR510): how its bootloader boots, and a probe for its screen

**Type:** porting, research · **Owner:** `MOB` (Claude session) · **Priority:** P2 · **Status:** in progress (2026-12-12: U-Boot runs from `boot_a`, reads the microSD and returns to fastboot by itself; MIND's loader from the card not tried yet) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer's POCO C40 is a candidate mobile test platform beside the X-Prime tablet ([100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md)). It is Xiaomi `frost`, model 220333QPG. Before MIND Core can run on it, we need to know:

- how its bootloader starts an image, and whether it can start one from RAM;
- where the framebuffer is that the bootloader leaves on the screen, and its pixel format;
- the EL at entry, and where the DTB is;
- which path leads to MIND's aarch64 EFI loader.

It is the maintainer's own phone. Every step so far has been a read or a RAM-only try, and nothing has been written to it.

## The phone, as read on 2026-12-12

From adb in Android, from `fastboot getvar all`, and from the live device tree's node names. The properties themselves are closed to the shell by SELinux.

- **SoC:**
  - JLQ JR510 (`/sys/devices/soc0`: machine `JLQ JR510`, family `Jmobile`, soc_id 494, fuse_state 1);
  - 8x Cortex-A55 r2 (part 0xd05, variant 2);
  - `ro.boot.hardware jlq`.
- **Memory and screen:** MemTotal 2742184 kB; panel 720x1650, `ro.sf.lcd_density` 320.
- **Software:**
  - Android 11, MIUI V13.0.17.0.RGFRUXM, security patch 2024-02;
  - kernel `5.4.242-jgki-perfuser-android11-2-g0ba9b7fb7be1`;
  - A/B with dynamic partitions; slot `_a` running.
- **fastboot:**
  - `unlocked:yes`, `secure:yes`, `anti:1`, `crc:1`;
  - `max-download-size:0x10000000`;
  - `current-slot:a`;
  - **both slots** `slot-successful:yes`, `slot-unbootable:no`, `slot-retry-count:4`.
- **Verified boot:** `ro.boot.verifiedbootstate orange`; vbmeta `unlocked`.
- **Partitions** (`getvar all`):
  - the boot chain: `bl2`, `bl31`, `uboot` (0x200000), `tos`, `rpm`, `scp`, `ddr`, each `_a/_b`;
  - the boot images: `boot` and `vendor_boot` (0x6000000 each), `dtbo` (0x1800000);
  - the others: `logo` and `fastboot_logo` (0x3000000 each), `vbmeta`, `vbmeta_system`, `super` (8 GiB), `userdata`, and more;
  - the eMMC is on sdhci 0x34458000 (`ro.boot.bootdevice`); a second sdhci sits at 0x34456000.
- **The live device tree** (node names):
  - display `30600000.display` with `30620000.dsi`; DRM `card0-DSI-1`;
  - UARTs at 0x30703000, 0x30704000 and 0x3450f000; timer 0x3070a000; GIC 0x30800000; `psci`; `firmware/optee`;
  - reserved memory:
    - modem@0x80000000, qbl@0x88000000, msadp@0x88200000, smem@0x88300000, wlan_msa@0x88700000;
    - atf@0x90000000, jtee@0x90200000;
    - adsp 1–4 (0x95400000, 0x97400000, 0x97800000, 0x33080000);
    - bridge/sshub/npu (0x98000000–0x98300000);
    - ramoops@0xe0000000;
    - `logo_mem_region`, `cm4_dump_mem`, `sdi`, `linux,cma`.

## What the public sources say

From Xiaomi's GPL kernel for frost, `MiCode/Xiaomi_Kernel_OpenSource` branch `frost-r-oss`, and from public TWRP device trees and a stock dump. These are statements from those sources, not from this phone unless marked.

- **The base DTB** is `arch/arm64/boot/dts/jlq/jlq_jr510.dts`. Board overlays come from `dtbo`, selected by `jlq,board-id`. The panels are overlays selected by `jlq,panel-id`:
  - BOE NT36525B;
  - Truly FT8006SAA.

  All are 720x1650 video-mode DSI panels with 4 lanes, RGB888.
- **`logo_mem_region`** is `<0 0xA0000000 0 0xC00000>` (12 MiB). The display node points at it with `logo-memory`.
- **The display controller** is an ARM **Mali-D32** at 0x30600000, size 0x20000.
  - The tree marks the controller and the DSI host `inited = "true"`, and JLQ's komeda driver then keeps the bootloader's set-up (`komeda_dev.c`).
  - Each layer block holds:
    - its control at +0xD0: bit 0 enable, bit 16 TBU (SMMU);
    - the format at +0xD8;
    - the input size at +0xE0;
    - the plane-0 address at +0x100/+0x104 and the stride at +0x108;
    - AFBC at +0x160.
  - The blocks are 0x200 bytes each, typed by bits 15:8 of their first word.
- **The console:**
  - `earlycon=uart8250,mmio32,0x3450F000 console=jlqttyS1,115200n8`, from `vendor_boot`'s command line;
  - the bootloader adds `panel_cfg=` and `display_init=`.
- **The watchdog:** `wdt0` is a DesignWare APB WDT at 0x30707000 (`jlq,ap_wdt`, bark 10 s).
- **Other firmware:** PSCI 1.0 over SMC; OP-TEE and Microtrust TEE; arch timer 19.2 MHz.
- **The boot images** (stock dump V13.0.7.0 and the TWRP trees):
  - `boot` is **header v3**, with an empty command line;
  - `vendor_boot` is `VNDRBOOT` v3, page 4096. It holds the base DTB (0x3e5f8 bytes) and the vendor ramdisk with the kernel modules;
  - the stock kernel is a gzip'd `Image`: `text_offset` 0x80000, flags 0xA.
- **The bootloader:**
  - no JLQ bootloader source is published;
  - one public note (`satrianaliqa/pococ40-kernelsu` README) says `fastboot boot` is not supported by the JR510 bootloader. This phone confirms it (below).

## The stock bootloader, read from the phone's own firmware

The source is the OTA for this phone's build, `miui_FROSTRUGlobal_V13.0.17.0.RGFRUXM_d1fa23bb88_11.0.zip` from `cdnorg.d.miui.com`. Only the bootloader partitions were taken out of its `payload.bin`, by HTTP range reads, and each matches the SHA-256 in the payload manifest. They were read with `strings` and `objdump` and never run. The binaries are Xiaomi's and JLQ's, so they stay on the maintainer's machine and out of the repository. The statements below are from these binaries, not from the phone running.

- **`uboot` is not U-Boot.** It is JLQ's **EDK2 UEFI**, built on Qualcomm's ABL code (`vendor/jlq/chipcode/jlq-uefi/edk2`, `JLQPkg/JR510Pkg`, built 2024-03-11). Its image (SHA-256 `40ccebae…7e72dfc4`):
  - has the header `IM*H` "BL33", with load address **0x8A800000**;
  - holds an LZMA-compressed firmware volume;
  - holds the drivers JlqDisplayDxe (with a GOP), MMCDxe, UFSDxe, DwUsbDxe, PmicDxe and GenericWatchdogDxe, and the apps AndroidFastbootApp and LinuxBootApp;
  - has **no FAT driver, no shell, no boot manager entry for an EFI file, and no SD-card boot**. UEFI variables are kept only in RAM. So this firmware cannot start an EFI program of ours.
- **Fastboot** has these commands:
  - upload, getvar, download, verify (refused), set_active, snapshot-update, flash, erase, continue, reboot-bootloader, reboot-recovery, reboot-fastboot, powerdown and oem;
  - `boot` answers `FAILthis command is not supported`, which is what the phone did;
  - `oem` takes fbreason, device-info, edl (needs a Mi token), get_token, unlock, lock and poweroff.
- **Unlocked state:** `State: Unlocked, AvbSlotVerify returned %a, continue boot`. An unlocked phone boots an image that fails AVB, in the orange state.
- **LinuxBootApp:**
  - parses boot v3 and vendor_boot v3, and unpacks a compressed kernel;
  - picks the base DTB from `vendor_boot`, then applies the `dtbo` overlays by board, panel and SVC id;
  - adds `panel_cfg=`, `androidboot.hwname=frost`, `androidboot.dtbo_idx=`, `androidboot.slot_suffix=` and more to the command line.
- **Load addresses** (from the disassembly; the image headers' addresses are ignored):
  - the base is hard-coded at **0xC0000000**, and the kernel goes to base + 0x8000;
  - the window ends at 0xC6400000. The ramdisk sits just below that end, and the DTB below the ramdisk.
  - Whether `text_offset` is then added was not traced. The probe is position-independent, and its `PC=` line will say.
- **The EL:** bl2 builds BL33's SPSR as 0x3C9 when EL2 exists. So the UEFI runs at **EL2**, and the kernel very likely does too; the probe's `EL` line will say.
- **The display:** JlqDisplayDxe brings up the Mali-D32 and draws `fastboot_logo_a/b`. That image is a raw 720x1650 frame, 4 bytes per pixel, fourth byte always 0, probably XRGB8888 (B, G, R, X in memory). `logo` holds four such frames, each in a 12 MiB slot, the size of `logo_mem_region`.
- **bl31** (SHA-256 `12f19cd0…2f10727c`):
  - at 0x90000000;
  - TF-A `v1.5(debug):c565f854-dirty`, JLQ platform code;
  - standard PSCI;
  - Microtrust TEE dispatcher.
- **bl2** (SHA-256 `63946cc2…aab30f077`):
  - at 0x33080000, in SRAM;
  - checks image and header hashes even with secure boot off;
  - chooses A/B slots.

  `soc0/fuse_state` reads 1 on this phone. Whether that means secure boot is fused on is not known.

## Run on the phone: `fastboot boot` is refused

2026-12-12, 01:30–01:32 UTC. `tools/jr510_probe/probe-jr510.img` (`069582bd…066155`, 16 KiB, header v3) was sent with `fastboot boot`:

- the download was accepted;
- `boot` was answered `OKAY`, then `FAIL this command is not supported`;
- the phone stayed in fastboot and answered `getvar` afterwards.

The first try's answers were shifted by one, because an earlier `getvar all` had been cut short. The second try was made with the protocol back in step and gave the same result. The phone was then returned to Android with `fastboot reboot`: slot `_a`, `sys.boot_completed 1`.

So on this phone (this bootloader, MIUI V13.0.17.0.RGFRUXM), **nothing can be started from RAM over USB**. An image runs only from a flashed `boot` slot.

## The probe

[`tools/jr510_probe/`](../tools/jr510_probe/README.md) is one position-independent arm64 Image, gzip'd, in a header-v3 boot image. It finds the framebuffer in the D32's layer registers and draws a report there, in the layer's own pixel format. The colour names the outcome:

- green: through a D32 layer;
- magenta: through `logo_mem_region` in the DTB;
- grey: at the default 0xA0000000.

The report shows:

- the EL, SCTLR, MIDR and MPIDR;
- the probe's load address;
- x0–x3 and CNTFRQ;
- the DTB's model, memory, reserved regions, board and panel ids, and the full command line;
- every D32 layer;
- the watchdog before and after it is turned off;
- three R/G/B bars;
- an `ALIVE` counter with seconds.

`test_probe.py` checks the header as a v3 parser reads it. It also runs the probe at EL2 on a Cortex-A55 in QEMU `virt`, with a fake D32 register file and watchdog in RAM: the screen is green, the bars are red, green and blue in ARGB8888, and the watchdog is kicked. This is evidence for QEMU only (MC-12.1).

## The boot path that remains, for the maintainer to decide

The only way left to run the probe is from slot b:

1. write `probe-jr510.img` to `boot_b`;
2. `fastboot set_active b`;
3. `fastboot reboot`.

Nothing else would change: `vendor_boot_b` and `dtbo_b` stay stock, so the bootloader still gives the probe its DTB and its display set-up. To return:

- from fastboot (power + volume down from off), `fastboot set_active a`. Slot a is untouched and proven;
- if the bootloader follows Android's A/B rules, it also falls back to slot a by itself once slot b's retries (4) are used up. Each forced reboot (power + volume down, about 10 s) uses one. This is not checked on this bootloader.

The maintainer's rules of 2026-12-12 allow writing `boot_b`, but `set_active` only to a proven slot. This path therefore waits for his yes.

**A risk to weigh first: slot b runs slot b's whole boot chain.** `bl2`, `bl31`, `uboot`, `tos`, `rpm`, `scp` and `ddr` all have `_a/_b` copies. After an A/B OTA, the inactive slot usually holds the **previous** firmware. If that firmware's anti-rollback index were lower than the fused one, Xiaomi's anti-rollback could refuse it. That is the hard-brick case `anti:1` warns of.

- `fastboot` reports slot b as `successful`, so it has booted on this phone before.
- Without root, its version cannot be read.

Ways to make it safe:

- confirm from the phone's update history that slot b's previous build carried anti 1, as 13.0.17 does;
- or let MIUI install the same build to slot b first (a full-OTA "reinstall" of 13.0.17.0 writes the inactive slot), so both slots carry the same bootloader. Then switch with `set_active b` only for the probe.

## Recommendation: the path to MIND's EFI loader on this phone

- **The phone's own UEFI cannot be used directly.** It is UEFI with a GOP at EL2, but it has no FAT, no shell and no way to choose an EFI file, and `fastboot boot` is disabled. It boots only Android boot images.
- **Recommended: our U-Boot with `EFI_LOADER` as the "kernel" of `boot_b`.** This is the same model as the tablet ([100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md)), and as mainline U-Boot on ABL phones.
  - JLQ's LinuxBootApp loads a header-v3 `boot` image whose kernel is a position-independent U-Boot in an arm64 Image header (`CONFIG_POSITION_INDEPENDENT`, gzip'd). It passes the DTB from `vendor_boot`, with memory and the command line filled in.
  - U-Boot then:
    - runs at EL2;
    - keeps the stock TF-A for PSCI;
    - takes a `simple-framebuffer` from the D32 layer the probe finds, which gives the EFI loader a GOP;
    - reads the microSD card on `sdhci@34456000` and starts `/EFI/BOOT/BOOTAA64.EFI`.
  - **The unknown is the SD host.** Both hosts are `jlq,sdhci-jlq` (`jlq_jr510.dts`). Their register set is SDHCI, but the clocks, PHY and regulators (the card's VMMC from the PMIC) are JLQ's own. The stock UEFI's MMCDxe sets the eMMC host up, and whether it leaves the SD host clocked is not known. U-Boot's generic `sdhci` driver may work if it is; otherwise a small JLQ glue driver is needed.
- **Second choice: EDK2 as the payload,** as the Qualcomm phone ports (edk2-msm, mu_silicium) do through ABL. It has a GOP through SimpleFbDxe. It could reach the SD card through `SdMmcPciHcDxe` on a non-discoverable SDHCI device, with the same unknown about the SD host.
- **What the storage would need:**
  - **microSD:** one FAT32 EFI system partition with `/EFI/BOOT/BOOTAA64.EFI` and MIND's files. The phone's boot ROM and bl2 load only from eMMC, so the card carries nothing of the boot chain.
  - **eMMC:** only `boot_b` (96 MiB) to hold U-Boot, plus `set_active b`.
    - `vendor_boot_b` and `dtbo_b` stay stock, as the DTB source;
    - slot a stays untouched, as the way back;
    - `userdata` and `super` are not needed.
  - Putting MIND itself on the eMMC would mean giving it `userdata`'s space. That is allowed once the photos are saved, but not needed for a microSD-first stand.

## Acceptance criteria

- [x] How this bootloader takes an image is recorded: JLQ's EDK2 UEFI (ABL-style), header v3 with vendor_boot, a gzip'd kernel at base 0xC0000000, and `fastboot boot` refused (checked on the phone).
- [x] A probe is built that finds the framebuffer from the D32 and the DTB and names the outcome by colour; it passes in QEMU.
- [x] The probe runs on the phone, and its screen is read and photographed: the EL, the DTB, the scanout layer and its format, the command line.
- [x] The path to MIND's EFI loader is recommended, with its unknowns.
- [x] U-Boot runs from `boot_a` on the phone: its console on the D32 layer, the memory and reserved ranges from the bootloader's tree.
- [x] U-Boot returns the phone to fastboot by itself (the reboot reason; Volume Down not tried yet).
- [x] U-Boot reads the microSD card.
- [ ] U-Boot starts MIND's `/EFI/BOOT/BOOTAA64.EFI` from the card.

## Related

- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md): the main task.
- [100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md): the same probe on the X-Prime tablet, whose LK does run images from RAM.

## Progress (2026-12-12): the probe ran on the phone, from boot_a

**How it ran.**
- The maintainer allowed the phone's data to go once his photos were saved. They were copied to his PC first: 59 files, 1.9 GB.
- `fastboot boot` is refused, so `probe-jr510.img` (SHA-256 `069582bd…`) was written to `boot_a` on the current slot, and the phone was rebooted.
- Nothing else was written: `vendor_boot_a`, `dtbo_a`, `vbmeta_a` and every bootloader partition are as they were.
- **The way back:** write `boot.img` from MIUI V13.0.17.0.RGFRUXM's official fastboot package into `boot_a` again. The package was fetched from Xiaomi's CDN and matches its published MD5 `f27c240ddb8077e74311957407fa63a1`; it is kept privately next to the photo.

**What the screen showed.** It was green ("FB FROM D32 LAYER"), photographed by the maintainer (kept privately):
```
EL2 SCTLR=30C50838 MIDR=412FD050
PC=0C0080000 CNTFRQ=19200000
X0=0C3923000 X1=0 X2=0 X3=0  MPIDR=81000400
DTB SIZE=064531  MEM 080000000 +0C0000000
D32 ARCH=4501000 CORE=00320001 INFO=00000127 BS 1E00=067202D0
*L0400 C=F0000001 F=08 AD=00 I=067202D0 P0=0A0000000 S=0B40
FB=0A0000000 720X1650 S=2880 F=08
BARS 1 RED 2 GREEN 3 BLUE
WDT C=00000002 T=00000000 AFTER=02
ALIVE 9142.. T=8555
```
**What the readings mean.** They hold for this phone, this build and this bootloader only (MC-12.1).

- **The CPU and its entry:**
  - The bootloader starts an arm64 kernel at **EL2**, at 0xC0080000 (base 0xC0000000 + 0x80000), with the DTB in x0 at 0xC3923000.
  - CPU0's MPIDR is 0x81000400.
  - The CPU is a Cortex-A55 r2p0 (MIDR 412FD050).
  - The counter runs at 19.2 MHz.
- **Memory:** 3 GiB, at 0x80000000 + 0xC0000000.
- **The screen:**
  - The bootloader leaves Mali-D32 layer 0 (0x400) scanning 0xA0000000: 720x1650, stride 2880, format 8.
  - Our pixels show red, green and blue in order, so the format is XRGB8888 as the probe draws it.
  - The panel string is `panel_cfg=xiaomi C3QP 35 02 0a HD+ video dsi panel`.
- **The watchdog:** WDT control 2. The probe kept running with ALIVE counting, so the watchdog did not reset it in the time watched.
- **Reserved memory:** the full list is in the photo. Among it: logo_mem 0xA0000000 +0xC00000, ATF 0x90000000 +0x200000, JTEE 0x90200000 +0x5000000, modem 0x80000000 +0x8000000, ramoops 0xE0000000 +0x400000, NPU 0x98300000 +0x500000.
- **Boot arguments:** `earlycon=uart8250,mmio32,0x3450F000`, `console=jlqttys1,115200n8`, the boot device `34458000.sdhci`, `androidboot.dtbo_idx=6,14,17`.

**Next:** a U-Boot with EFI as the kernel in `boot_a`, entered the same way, with the D32 layer as its `simple-framebuffer`; MIND's `BOOTAA64.EFI` from microSD (sdhci@34456000).

## Progress (2026-12-12): mainline U-Boot for the phone, built and run in QEMU

[`tools/jr510_uboot/`](../tools/jr510_uboot/README.md) builds mainline U-Boot v2026.10 (pinned, SHA-256 checked) as the kernel of a header-v3 boot image for `boot_a`, as `tools/mt6737_uboot/` does for the tablet. The image is `uboot-jr510.img` (U-Boot `ab484153…`, image `dd53ea5b…`); two builds came out the same.

**What it does:**
- It starts at EL2 on the stock TF-A and initialises no DRAM, PLL or clock.
- It keeps x0 and paints mark 0 at its first instruction. The marks 0–6 in the bottom row of the screen show how far it got before its console.
- It takes the memory, the reserved ranges and `/memreserve/` from the tree in x0, with the ranges of the stock tree as a fallback:
  - the no-map ranges stay out of its MMU map;
  - every range in DRAM is kept out of lmb and marked reserved in the EFI memory map;
  - every range goes into the OS's tree as no-map;
  - U-Boot relocates below 4 GiB, under any range reserved there.
- Its console is the D32 layer at 0xA0000000 as a `simple-framebuffer`, which also gives EFI a GOP.
- The UART is described but disabled: nothing is wired to it, and a stalled UART would stop U-Boot before the screen.
- **The keys and the reboot reason** go through the PMIC (PM6125 on Qualcomm's SPMI arbiter v5 at 0x21c40000, as in the stock tree), with U-Boot's own `spmi-msm`, `pmic_qcom` and `button-qcom-pmic` drivers:
  - Volume Down is PON `RESIN`;
  - `mind_fastboot` writes 3 to PM6125 0x6140 and resets through PSCI.
- **The microSD host** (sd0, a Synopsys DWC MSHC) has a small glue, `jlq_sdhci.c`, following the stock `sdhci-jlq` driver:
  - it opens the gates and releases the reset in hblk (0x34459000);
  - the card clock is top_crg 0x198's divider of the 800 MHz `pll_comm`, with the SDHCI divider at 0;
  - it sets the PHY's drive delay line and bypasses the sample delay line;
  - the card supply is PM6125 L22 at 2.95 V, the I/O supply L5;
  - the pins are those of the stock tree;
  - transfers are PIO.

  It is bound only when the boot script asks, after the console is up. It refuses the eMMC host, which U-Boot's tree does not even describe. `CONFIG_MMC_WRITE` is off, so no card can be written. No environment is kept on a disk.
- **The boot script:**
  1. Volume Down sends the phone to fastboot at once;
  2. it probes the microSD and starts `/EFI/BOOT/BOOTAA64.EFI` from `mmc 0:1`, MIND's image's boot partition;
  3. with no loader, it shows its facts (`mind_info`), counts down 60 s and resets into fastboot.

  If the reason still reads 3 when U-Boot starts, the bootloader did not act on it, and the automatic return stays off so that the phone cannot loop.

**How the stock bootloader enters fastboot**, read from its JR510Dxe module (disassembly of the V13.0.17.0 `uboot` image, not run):
- It reads PM6125 0x6140 and copies it to PON 0x850.
- Reason 3 gives boot mode 2, which is fastboot; so do 5 and 6. Reason 2 and the Volume Up GPIO give mode 1, recovery.
- With no reason, PON `RT_STS` (0x810) bit 1, Volume Down, also gives mode 2.
- The mode goes to bits 23:20 of 0x34510F00.
- Other modules clear 0x6140 and 0x8D0.

This matches the stock kernel's `jlq-poweroff.c`, which writes 3 there for `reboot bootloader`.

**In QEMU** (`virt`, EL2, Cortex-A55, 4 GiB, the phone's registers in the empty PCIe window), with the stock tree of V13.0.17.0 in x0:
- U-Boot reaches its console on the framebuffer;
- it reads the memory and the 19 reserved ranges and keeps them;
- `efidebug memmap` shows them as `ReservedMemory`, and `bootefi hello` runs with a Graphics Output protocol.

The PMIC, the keys and the SD host fail there, as they must. This is evidence for QEMU only (MC-12.1). It says nothing about the phone's SPMI arbiter, its SD host or its bootloader.

**Next:** run it on the phone. This needs the maintainer once, to put the phone into fastboot. If the return works, the later cycles come back by themselves.

## Run on the phone (2026-12-12, run 2): U-Boot up, back to fastboot by itself, the card silent

The maintainer put the phone into fastboot and a microSD card into its tray. `uboot-jr510.img` (`dd53ea5b…`, commit `34a596e5f`) was written to `boot_a` and the phone rebooted. He filmed the screen; six photos are kept privately.

**What the screen showed** (holds for this phone, this bootloader, this image; MC-12.1):
- The banner `U-Boot 2026.10-mind-dirty`, `Model: Xiaomi POCO C40 (frost, JLQ JR510)`, `DRAM: 3 GiB`.
- **At EL2,** relocated to 0xFFD92000, top of its RAM 0x100000000.
- **The bootloader's tree at 0xC3923000**, `jlq,armv8`, 410929 bytes, with its command line.
- **Memory** 0x80000000 + 0xC0000000. The MMU map leaves the no-map ranges out.
- **Reserved ranges:** 19, every one in DRAM kept from lmb and EFI, none failed.
- **D32 layer 0:** control 0xF0000001, plane 0xA0000000; the console drew there. The watchdog's control reads 2 (off).
- **PMIC:**
  - the reboot reason at start was 0;
  - PON reason 3, PON 0x84C 1;
  - Power and Volume Down were read as `<inactive>`.
- **The return to fastboot works.** After the 60 s countdown, U-Boot wrote reason 3 and reset through PSCI. The phone came up in fastboot by itself (`31ef:4ee0`). It needs no hands for later runs.
- **The microSD did not answer:**
  - card detect (GPIO35) read 0, a card present (active low);
  - the hblk gates for sd0 were already open; its reset bits were held and were released (0x007FF000 to 0x007FFFC0);
  - top_crg 0x198 read 7: divider 3, so 200 MHz, gate on;
  - the pins went from 0x200 to 0x130 (CLK 0x030);
  - host version 0x0005 (SDHCI 4.20);
  - the vendor area at 0x140 reads `*081` and `**ag`: a Synopsys DWC MSHC 1.80a;
  - capabilities 0x3D69D093 and 0x08008077, with 3.3 V and 1.8 V;
  - the card clock was set to 400 kHz (divider 1999), but `mmc dev 0` failed without a message.

**Why:** the card was never powered. The stock tree has PM6125's regulators on SPMI **slave 1**, and U-Boot wrote to slave 0:
- the read of "L5" at 0x4400 failed (-22): no such peripheral on slave 0;
- the "L22" writes went to slave 0's peripheral 0x55. That peripheral is not in the stock tree. It read 0, 0 and bit 7 clear before, and took 0x86, 0x0B and 0x80 at 0x40, 0x41 and 0x46.

The phone went on to fastboot normally. These three writes to an unknown PMIC peripheral are a mistake of this run.

**Fixed in run 3:**
- the supplies on slave 1 (`pmic@1` in U-Boot's tree);
- slave 0's peripheral 0x55 put back to 0 while it still holds run 2's values, with its type and subtype shown;
- the top_crg divider read back;
- the first 28 SD commands and each clock and bus change shown with the host's registers.

Run 3 (`62e4bb9e…`) ran at 09:41–09:43 UTC and came back to fastboot by itself, but its screen was not seen. Run 4 (`13d3e160…`, U-Boot `7cff3dbf…`) adds two things:
- 15 s on screen after the card's lines;
- a summary of the card (`mmc info` and the partitions, or "the card did not answer") under the facts during the 60 s countdown.

It ran once unseen (09:45–09:47 UTC), came back to fastboot, and waits there to be run again while the screen is photographed.

## Run on the phone (2026-12-12, run 5): the microSD reads

Run 4's image (`13d3e160…`) was started from fastboot at 09:48:33 UTC. The maintainer photographed the screen (six photos, kept privately) and saw nothing unusual on the phone. The card was the 16 GB card in the tray, as it came.

**What the screen showed:**
- **PMIC slave 0, peripheral 0x55:** type 6, subtype 9. Registers 0x40, 0x41 and 0x46 read 0, so run 2's writes are undone; run 3 or 4 put them back.
- **The card's bring-up:**
  - CMD0, then CMD8 `000001aa` answered `000001aa`: an SD 2.0 card;
  - CMD55/ACMD41 `40300000` pairs, with the OCR going from `00ff8000` to ready;
  - then the card clock went to 25 MHz (divider 31).
- **`mmc info`:**
  - `Name: APPSD`, SD 2.0, high capacity, 14.6 GiB;
  - 4-bit bus at 25 MHz, `Mode: SD High Speed (50MHz)`.
- **The partition table:** DOS. Part 1 starts at sector 31048, is 30592824 sectors long, type 0x0C, boot flag set, ID `1044573f-01`.
- The card has no `/EFI/BOOT/BOOTAA64.EFI`. U-Boot counted down 60 s and reset, and the phone came back to fastboot by itself.

So, on this phone and this card, the sd0 host works with:
- top_crg's divider for the clock;
- hblk's reset released;
- PM6125 slave 1 L22 at 2.95 V;
- the stock pins;
- PIO transfers.

This is evidence for this configuration only (MC-12.1).

**Next:** MIND's aarch64 image on this card, written by the maintainer on LEG9. U-Boot starts its `BOOTAA64.EFI` from `mmc 0:1` and gives it:
- a GOP on the D32 layer;
- the EFI memory map with the reserved ranges;
- its tree: GICv3 at 0x30800000/0x30840000, the arch timer, PSCI over SMC, the eight CPUs, the `simple-framebuffer` and every reserved range as no-map.

MIND has no driver for this SD host. Its kernel is expected to stop once it looks for its boot volume.

**MIND's image for the card:**
- built from `origin/main` `fa0c37725` with `04_make_usb_image_aarch64.sh`;
- `mind-core-usb-aarch64.img`, 729808896 bytes, SHA-256 `1032be1b…`;
- MBR: part 1 is the FAT16 EFI system partition (type 0xEF, 503 MiB), part 2 the log (0x0E), part 3 the store (0x7F).

It is staged with its MANIFEST in `C:\common_virtual\Culture\mind-images\poco-c40-fa0c37725\` for `build-and-write.sh --image`.

**In QEMU,** U-Boot ran MIND's `BOOTAA64.EFI` from that image. The image was mapped as a RAM disk with `blkmap` (a test build only, not the phone's). Behind it:
- MIND's kernel started at EL1, having left EL2 itself;
- it drew on the 720x1650 framebuffer at 0xA0000000 and read U-Boot's tree (8192 bytes);
- it reached `INIT STARTED`.

QEMU only (MC-12.1): QEMU has no GIC at the phone's addresses.

**Run 6's U-Boot** (`79473e3d…`, image `664ecafb…`) is in `boot_a` and has not run yet:
- the reserved-memory nodes in the OS's tree are named without the bootloader's '@';
- the one-time undo of run 2's PMIC writes is gone. Run 5 read those registers back at 0.

## Progress (2026-12-12, 10:26 UTC): MIND Core boots on the POCO C40 to its shell

**The card and the start.**
- The maintainer wrote MIND's aarch64 image (`origin/main` fa0c37725, SHA-256 `1032be1b…`) to the microSD card with `build-and-write.sh --image`.
- U-Boot (run 6, `664ecafb…` in `boot_a`) read the card's MIND partitions: 1 EFI at sector 63, 2 the log, 3 the store (`be1afdfa-01..03`).
- It then printed `=== MIND: starting /EFI/BOOT/BOOTAA64.EFI from mmc 0:1 ===`, read `160768 bytes … in 44 ms` and booted it.

**MIND's loader.**
- It printed `MIND CORE BOOT: STARTED; READING THE KERNEL AND THE SERVICES FROM ITS OWN VOLUME`.
- Then it offered `ESC OR S WITHIN 1 S: A SAFE START`.

**The kernel, init and the services ran.** In the photos, init:
- starts nnd, updater, clipboard and shell;
- refuses httpd and sshd for their policy, as on every machine with no network grant;
- reports `display`, `sunxi_display` and `sunxi_ir` `NOT STARTED: NO DEVICE`, and `NO SERIAL LINE: NO PL011 CONSOLE TO LEND`;
- reaches `[INIT] RECOVERY RESERVE 32 MIB`, `HARDWARE REPORT: NO LOG VOLUME, NOT WRITTEN`, `THE POWER BUTTON IS NOT READ: NO FADT`, `PLATFORM PRIVILEGE DROPPED`, `[INIT] READY`.

**The screen.** The compositor runs on the 720x1650 screen: `[COMPOSITOR] SCREEN OF PID 25 IN FRONT`, first frame in 13 ms, then two frames a second. The shell's first frame is `720X1650 AT 0.4 S`.

**Memory and the prompt.**
- The block store runs on a RAM disk (`RAM DISK OUTLIVES NO RESET`), with `NO CALENDAR CLOCK`.
- The screen ends `UP 17 S` and `MIND>`, with the cursor at the prompt.

**Not yet:**
- No input: MIND has no driver here for the PMIC's keys or the touch panel.
- No storage of its own: there is no driver for the JLQ SD host, so there is no log or store volume on the card.
- No network or USB.
- Once MIND runs, the phone does not return to fastboot by itself: power and volume-down, held about 10 s, bring it back.

This is evidence for this phone, this U-Boot and this image only (MC-12.1). Photos are kept privately in `~/.local/share/mind-bench/poco/mind-run1-20261212/`.
