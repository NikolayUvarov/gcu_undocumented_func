# 100005-MOB-0026 — The X-Prime A15 Max: how its LK boots, and our first code on its screen

**Type:** porting, research · **Owner:** `MOB` (Claude session) · **Priority:** P1 · **Status:** in progress (2026-12-12: the AArch64 probe ran and drew on the screen; the other two images, the screen's text and the backup wait for the maintainer) · **Blocked by:** the maintainer's hands at the tablet · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

Before MIND Core can boot on the tablet, we need to know four things:

- how its LK starts a boot image;
- whether our code can run in AArch64 even though the stock kernel is 32-bit;
- where the screen's framebuffer is and what its pixel format is;
- how to back up the eMMC before anything is ever written to it.

## How LK boots an image

This is read from MediaTek's public LK trees for mt6735. They are `orangepi-xunlong/OrangePi4G-iot_bootloader` (alps M0, 2019) and `svoboda18/lk` (later; it has `project/k37mv1_bsp.mk`). The tablet's own LK binary has not been read yet; the backup will give it. Each point below is marked either as from those trees or as seen on this tablet.

- **The boot image:** Android header v0 with page size 2048 (trees; the tablet accepted such images on 2026-12-12). `fastboot boot` takes any image up to `max-download-size` 128 MiB, which it downloads to `SCRATCH_ADDR` 0x45000000. It refuses a kernel or ramdisk that overlaps LK (0x41E00000, 4 MiB) or that buffer.
- **Addresses** (K37MV1 reference: base 0x40000000):
  - kernel +0x8000 (+0x80000 for arm64);
  - ramdisk 0x44000000;
  - tags/DTB 0x4E000000.
- **The DTB:**
  - mt6735 builds with `CFG_DTB_EARLY_LOADER_SUPPORT := yes`. At start-up LK reads the DTB appended to the kernel in the **flashed** boot partition and copies it to that header's `tags_addr`.
  - For any later boot, `fastboot boot` included, LK adds its properties to the DTB already at `tags_addr`: `/memory` reg, and in `/chosen` `bootargs`, `atag,*` and `atag,videolfb`.
  - So a booted image must use the stock tags address. It must still carry a DTB of its own:
    - a zImage at `kernel + (word[0x2c] − word[0x28])`;
    - an `Image.gz`, found by searching back from its end.
  - LK hangs with "Can't find device tree" if that DTB is missing.
- **32 or 64 bits:**
  - LK takes the kernel's width from the cmdline: `bootopt=64S3,32N2,64N2`, where the two characters 0x12 after `bootopt=` are `64` or `32`.
  - In the M0 tree it parses only the **flashed** boot image's header, at start-up.
  - In the later tree, `fastboot boot` parses the downloaded header (`load_bootinfo_bootimg`). Which one this LK is remains to be seen: `probe-a64.img` answers it.
  - A 64-bit kernel must be gzip'd (`decompress_kernel` is `gunzip`). It is unpacked to `kernel_addr`, which must be 512 KiB aligned.
  - AArch64 is entered through the secure monitor (`jumparch64_smc`): SMC `0x82000200` with r1 = entry, r2 = DTB (x0), r3 = x1 and r4 = 1.
  - A 32-bit kernel is entered with r0 = 0, r1 = machtype and r2 = the DTB.
- **The framebuffer** (trees):
  - `atag,videolfb` holds u64 `fb_base`, then u32 `islcmfound`, `fps` and `vram`, all native little-endian, then the LCM's name.
  - Pages are `ALIGN(800, 32) × 1280 × 4` bytes, so the pitch is 3200.
  - `vram` = pages + a 16-bit debug layer, 64 KiB aligned.
  - LK leaves the display engine scanning out: `platform_uninit` turns off only the LEDs, not the backlight.
  - LK's own pixels are what MediaTek calls `eBGRA8888`.
- **The watchdog** (TOPRGU 0x10212000) is left running and kicked at hand-off. The probe stops it the way LK's `mtk_wdt_disable` does.

## The probe

[`tools/mt6737_probe/`](../tools/mt6737_probe/README.md) builds three boot images from one C file. Each finds LK's framebuffer through the DTB, paints the screen and prints what it found:

- the CPU mode or EL, MIDR and SCTLR;
- the DTB's address and size;
- `atag,videolfb`;
- the memory range;
- the pages used.

It also shows three test bars, the keypad's `KP_MEM1–5` live and an `ALIVE` counter.

`test_probe.py` checks the images as LK parses them and runs the AArch32 and AArch64 code in QEMU `virt` with a DTB shaped like LK's. Both pass (QEMU only, MC-12.1). The toolchains were arm-none-eabi-gcc 13.2.1 and aarch64-linux-gnu-gcc 13.3.0.

## Runs on the tablet

| When (UTC) | Image (SHA-256) | What LK did | What the screen showed (the maintainer) |
|---|---|---|---|
| 2026-12-11 22:19 | `probe-a32to64.img` (`91838df4…4d0c79`) | `fastboot boot`: OKAY, then the USB device left. It did not come back in 2 minutes, so no watchdog reset happened. | **A green screen.** The word ALIVE with digits running. Three rectangles, red, green and blue, with 1, 2 and 3 in them. |

What follows from this run, for this tablet with its stock LK and ATF:

- **Our A32 code ran**, entered by LK as a 32-bit kernel.
- **The secure monitor switched to AArch64,** and our A64 code ran. The screen was green, not the stub's grey, and not red, which would mean the SMC returned.
- **The framebuffer:**
  - the DTB LK passed has it in `atag,videolfb`;
  - the display engine keeps scanning it after LK hands off;
  - the counter keeps running, so the probe stopped the watchdog (or none was armed).
- **The pixel format:** bar 1 (word `0xFFFF0000`) is red, bar 2 (`0xFF00FF00`) green, bar 3 (`0xFF0000FF`) blue. A 32-bit pixel is `0xAARRGGBB`, little-endian in memory (bytes B, G, R, A). That is Linux's `XRGB8888`/`ARGB8888`, a GOP's `PixelBlueGreenRedReserved8BitPerColor`, and MediaTek's `eBGRA8888`.

**Still to read from the screen:**

- the EL;
- the `VIDEOLFB FB=` address, `VRAM`, `FPS` and the LCM's name;
- `PAGES`;
- `MEMORY`;
- whether the `KEYS` digits change when a volume key is held.

**Still to run:** `probe-a64.img` (whether LK honours the downloaded `bootopt`) and `probe-a32.img` (blue).

## Phase 2: the path to MIND's aarch64 EFI loader

MIND's loader is the UEFI application `BOOTAA64.EFI`. It draws through a GOP and reads its disk through UEFI. The options:

- **(a) U-Boot with `EFI_LOADER` — recommended.**
  - **A port exists:** `gitlab.com/alifilhan0/u-boot`, branch `mt6735-master` (2025-05-19, on v2025.07-rc2). It has:
    - `board/mediatek/mt6735` and `arch/arm/mach-mediatek/mt6735`;
    - `mt6735.dtsi`, with MSDC0 and MSDC1 (`mediatek,mt6735-mmc`), MUSB, the PMIC wrapper, I2C, pinctrl and the watchdog.
  - **What it lacks:** a display driver.
  - **As built, it replaces LK:** it is a FIT of U-Boot at 0x41E00000 and its own BL31 at 0x43000000, written to the `lk` partition. That is not allowed before the backup and the maintainer's yes, and it would replace the stock ATF.
  - **The path:**
    1. Build it as an arm64 "kernel" that LK starts: no PLL or DRAM init, the stock ATF kept, and the text at a 512 KiB-aligned address.
    2. Enter it through the stub proved today, or as an `Image.gz` if `probe-a64.img` shows LK honours `bootopt`.
    3. Give it a `simple-framebuffer` node made from `atag,videolfb` (800×1280, stride 3200, `x8r8g8b8`). `CONFIG_VIDEO_SIMPLE` then makes a GOP for the EFI loader.
    4. Start MIND's loader from the microSD card (MSDC1).
  - **The build** is pinned and fetched by a script, like `tools/a733_firmware` for the A733's EDK2. U-Boot is GPL-2.0 and goes in THIRD_PARTY.md with the script.
  - **Not known yet:**
    - whether that port's MSDC driver works on this board;
    - whether the stock ATF offers PSCI for the other three CPUs;
    - the EL at entry (the screen's `CPU: EL` line).
- **(b) A small stage of our own, without EFI.** MIND has no non-UEFI entry on aarch64. This stage would have to:
  - either provide enough of UEFI (boot services, GOP, block I/O, a file system), which repeats U-Boot's EFI loader;
  - or start the MIND kernel directly, under a new board hand-off contract that `PRT` and `KRN` would have to define.

  This is a fallback only.
- **(c) EDK2 with `SimpleFbDxe`,** as the Qualcomm phone ports do. The GOP is easy, but EDK2 has no driver for the mt6735 MSDC, so it cannot read the microSD card. This is the second choice, if U-Boot's MSDC fails.

## The BROM backup (prepared, not run)

- **mtkclient:**
  - installed from `github.com/bkerler/mtkclient` at commit `f591dcffa906` (GPL-3.0, a tool on the maintainer's machine, not in the repository);
  - in a venv under `~/.local/share/mind-bench/tablet/mtkclient` on LEG9, with only its command-line dependencies.
- **The script:** `~/.local/share/mind-bench/tablet/backup.sh` reads into `backup-YYYYMMDD/`:
  - the GPT;
  - the eMMC's boot1 (the preloader) and boot2;
  - every partition (`rl`);
  - SHA-256 sums of all of it.

  It holds read commands only, and refuses to run if its script holds any other.
- **The steps, which need the maintainer's hands:**
  1. **On LEG9, in an elevated PowerShell** (UAC), keep sharing the tablet's download modes while it is plugged in:
     ```powershell
     while ($true) { usbipd bind --force -i 0e8d:0003 2>$null; usbipd bind --force -i 0e8d:2000 2>$null; usbipd attach --wsl -i 0e8d:0003 2>$null; usbipd attach --wsl -i 0e8d:2000 2>$null; Start-Sleep -Milliseconds 200 }
     ```
  2. **In WSL,** start `~/.local/share/mind-bench/tablet/backup.sh`. It waits for the device.
  3. **On the tablet:** hold power for about 10 s until it is off, and unplug USB. Hold **volume up** (on some MT6737 boards it is volume down, or both) and plug USB in. Keep holding the key until the log shows the BROM handshake.
  4. If BROM is not caught, plug in with no key held. mtkclient then works through the preloader (`0e8d:2000`), if the preloader allows it.
  5. When it ends, Ctrl-C the PowerShell loop and hold power for 10 s.

## Acceptance criteria

- [x] How LK boots a boot image is recorded: the header, page size, addresses, the DTB and the 32/64-bit choice (from public sources; the parts checked on the tablet are marked).
- [x] An AArch64 image of ours ran on the tablet and filled the screen (green, through the A32 stub and the secure monitor, 2026-12-12).
- [ ] The AArch32 probe (blue) and the native `Image.gz` path run, each with what the screen showed.
- [ ] The framebuffer's address, `vram`, pages and the LCM's name are read from the screen and recorded.
- [x] The phase 2 path is recommended, with its unknowns.
- [ ] The BROM backup is taken and its hashes recorded (prepared; needs the maintainer).

## Related

- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md): the main task.
- [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md): a board's boot contract through a third-party UEFI, the model for phase 2.

## Progress (2026-12-12): the probe's screen, read by the maintainer

`probe-a32to64.img` on the tablet, as photographed by the maintainer (the photo is kept privately, `~/.local/share/mind-bench/tablet/probe-a32to64-screen-20261212.jpg`):
```
MIND CORE MT6737 PROBE 100005-MOB-0026
AARCH64 (GREEN), ENTERED BY OUR A32 STUB
CPU: EL2 SCTLR=30C50830
MIDR=410FD034
DTB=4E000000 ARG=4D494E44
DTB SIZE=00013BD2 BOOTARGS
VIDEOLFB FB=00BF210000
VRAM=00DB0000 FPS=5628 FOUND=1
LCM=JD9365D_HD_DSI_VDO_BOE_LHYJ_H3
BOOTARGS LCM=1-JD9365D_HD_DSI_VDO_BOE_LHYJ_…
MEMORY 080000000 +03F210000
FB USED=0BF210000 PAGES=3
BY VIDEOLFB, PITCH 3200
BARS: 1=FFFF0000 2=FF00FF00 3=FF0000FF
KEYS KP_MEM1-5: FFFF FFFF FFFF FFFF 00FF
ALIVE 192530
```
What it says, for this tablet and this LK only (MC-12.1):
- **Our AArch64 code runs at EL2.** The stock ATF drops to EL2, not EL1, which leaves MIND's kernel the hypervisor level as on the boards.
- **The CPU** is a Cortex-A53 r0p4 (MIDR 410FD034).
- **The framebuffer** is at 0xBF210000, in a VRAM reserve of 0xDB0000 bytes (13.7 MiB), three pages, pitch 3200 (800 × 4 bytes). The refresh is 56.28 Hz.
- **The panel** is a BOE panel on a Jadard JD9365D DSI controller, video mode (`JD9365D_HD_DSI_VDO_BOE_LHYJ_H3`).
- **Pixel words** read in the order drawn: red, green, blue.
- **The keypad's registers** read FFFF FFFF FFFF FFFF 00FF with no key held. Whether a held volume key changes them is not reported yet.
- **The DTB's memory node** reads 0x80000000 + 0x3F210000. Next to the 2 GB of RAM Android reported, this needs reading again from the DTB's full memory list.

## Progress (2026-12-12): the other two images

- **`probe-a32.img`** (AArch32, entered by LK): the screen turned blue, as designed. It showed `CPU: SVC CPSR=600001D3`, `MIDR=410FD034 SCTLR=00C5083A`, the same DTB address (4E000000, size 13BD2) and framebuffer (0xBF210000, pitch 3200), the bars in order, and `ALIVE` counting. So LK starts a 32-bit image in SVC mode and passes the DTB in r2.
- **`probe-a64.img`** (an arm64 Image, no stub): the screen stayed on the X-Prime logo, and the probe never drew. This LK does not start an AArch64 image downloaded by `fastboot boot`. It takes the 32/64-bit choice from the flashed boot partition, as the older mt6735 LK tree does.

**The route into AArch64 is our A32 stub** (`probe-a32to64.img`'s SMC 0x82000200), which reached EL2. Phase 2 builds on it: the stub starts U-Boot (or MIND's own stage) as its AArch64 payload. The photos of both screens are kept privately next to the first one.

## Progress (2026-12-12): phase 2, U-Boot from RAM

**What is built** (`tools/mt6737_uboot/`, [README](../tools/mt6737_uboot/README.md)):
- `build.sh` fetches the mt6735 U-Boot port (gitlab.com/alifilhan0/u-boot, `mt6735-master`, commit `1144734c36e7`, v2025.07-rc2, GPL-2.0+) into a cache, applies `mind.patch` and `files/`, builds `mt6735_xprime_a15max_defconfig` and checks the hash. It then has `tools/mt6737_probe/build.py --uboot` wrap it in `uboot-a32to64.img`: the A32 stub, a 26-instruction A64 trampoline at 0x40080000, and U-Boot at 0x40200000.
- **U-Boot as built** (`CONFIG_MT6735_PRIOR_STAGE`):
  - no SPL, no DRAM, PLL, clock-tree or timer set-up: the stub's word, LK's state, is kept;
  - the memory and reserved ranges from LK's tree at 0x4E000000, the latter kept out of lmb and marked reserved in the EFI map;
  - the console on LK's framebuffer as a `simple-framebuffer` (0xBF210000, 800x1280, x8r8g8b8, 12x22 font), EFI GOP from it;
  - MSDC0 (eMMC) and MSDC1 (microSD) with their clocks read from LK's topckgen setting, the card's VMCH/VMC from the MT6328;
  - the EFI loader, FAT, `bootefi`, bootstd; the environment nowhere, no `saveenv`, no FAT write, no watchdog, no USB, no network;
  - **the eMMC read-only in the MSDC driver** (`mind,read-only`): every command that writes, erases, locks or protects it is refused, and CMD6 may set only bus width, timing and erase-group definition.
  - The boot command waits 10 s, shows `mmc list` and `mmc info` for both, waits 20 s, then `bootefi`s `/EFI/BOOT/BOOTAA64.EFI` from `mmc 1:1`.
- **Marks** on the bottom row, so a hang tells where: 0 stub (white), 1 trampoline (orange), 2 U-Boot's first instruction (yellow), 3 C before driver model (lime), 4 driver model bound (green), 5 relocated (cyan), 6 memory map (blue), 7 MMC hosts probed (magenta); a red bar above them if U-Boot hung on an error.
- **In QEMU `virt`** (EL2, 2 GiB, an LK-shaped tree; evidence for QEMU only, MC-12.1): U-Boot reached its console on the emulated framebuffer, read the LK tree's ranges and reserved them, and ran its boot command; the stub's screen drew in `qemu-system-arm`; the trampoline jumped into U-Boot. QEMU has no MSDC, PMIC or MTK secure monitor, so it says nothing about those on the tablet.

**Run 1** (2026-12-11 23:39 UTC, `uboot-a32to64.img` `73567707…4535e`, U-Boot entered at 0x40200000 directly): the stub's grey screen, mark 0 only; it never turned green or red (photo kept privately, `uboot-try1-screen-20261212.jpg`). So the SMC did not return, and U-Boot drew none of its marks, which were then only from its first C code onward. The stub's screen read LK's tree for the first time in full:
```
MEMORY 040000000 +040000000
MEMORY 080000000 +03F210000
RSV 043000000 +00030000 ATF-RESERVED-MEMORY
RSV 043F00000 +00010000 RAM_CONSOLE-RESERVE
RSV 043FF0000 +00010000 MINIRDUMP-RESERVED-
RSV 043F10000 +000E0000 PSTORE-RESERVED-MEM
CNTFRQ=13000000
```
- The memory is two ranges, 0x40000000–0x80000000 and 0x80000000–0xBF210000, with the framebuffer right after; the DTB's earlier `MEMORY 080000000 +03F210000` line was the second range.
- The counter runs at 13 MHz, as U-Boot expects.

**Run 2** is built (`uboot-a32to64.img` `7d2e46d3…5fd5cd`): the secure monitor enters the trampoline at 0x40080000, where the probe's A64 code ran in phase 1, and the marks start at U-Boot's first instruction.
