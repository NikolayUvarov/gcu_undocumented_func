# 100005-MOB-0027 — The POCO C40 (JLQ JR510): how its bootloader boots, and a probe for its screen

**Type:** porting, research · **Owner:** `MOB` (Claude session) · **Priority:** P2 · **Status:** in progress (2026-12-12: the probe is built and passes in QEMU. `fastboot boot` is refused on this phone, so the probe has not run there yet) · **Blocked by:** the maintainer's decision on a boot path (writing `boot_b` and switching to slot b once) · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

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
  - no JLQ U-Boot source is published;
  - one public note (`satrianaliqa/pococ40-kernelsu` README) says `fastboot boot` is not supported by the JR510 bootloader. This phone confirms it (below).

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

## Acceptance criteria

- [x] How this bootloader takes an image is recorded: header v3 with vendor_boot, the kernel format, and `fastboot boot` refused (checked on the phone).
- [x] A probe is built that finds the framebuffer from the D32 and the DTB and names the outcome by colour; it passes in QEMU.
- [ ] The probe runs on the phone, and its screen is read and photographed: the EL, the DTB, the scanout layer and its format, the command line.
- [ ] The path to MIND's EFI loader is recommended, with its unknowns.

## Related

- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md): the main task.
- [100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md): the same probe on the X-Prime tablet, whose LK does run images from RAM.
