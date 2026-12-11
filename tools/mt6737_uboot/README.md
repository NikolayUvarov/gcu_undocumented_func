# U-Boot for the X-Prime A15 Max, from RAM (100005-MOB-0026)

The tablet's stock LK starts only 32-bit images. `uboot-a32to64.img` is the probe's A32 stub (`tools/mt6737_probe`) carrying U-Boot: the stub draws its screen, copies U-Boot to 0x40200000 and a small trampoline to 0x40080000, and asks the secure monitor (SMC `0x82000200`) to enter the trampoline in AArch64. U-Boot then runs at EL2 on what LK left: its clocks, DRAM, PMIC wrapper and display. Nothing is written to the tablet.

## Build

```sh
tools/mt6737_uboot/build.sh --out /tmp/mt6737        # needs git, aarch64-linux-gnu-gcc, arm-none-eabi-gcc, U-Boot's host tools' dependencies
```

It fetches the mt6735 port at its pinned commit into `~/.cache/mind/mt6737-uboot` (never into this repository), applies `mind.patch`, copies `files/` over it, builds `mt6735_xprime_a15max_defconfig`, checks `u-boot.bin` against the recorded SHA-256 and writes `uboot-a32to64.img`.

| File | What it is |
|---|---|
| `mind.patch` | Changes to the port: the `MT6735_PRIOR_STAGE` option, no PLL/DRAM/timer set-up, the PMIC wrapper left as set up, the MSDC clocks read from LK's mux setting (`mind,lk-clock`), the eMMC read-only in the MSDC driver (`mind,read-only`) |
| `files/arch/arm/mach-mediatek/mt6735/mind_lk.c` | Memory and reserved ranges from LK's tree at 0x4E000000, the marks, the banner |
| `files/arch/arm/mach-mediatek/mt6735/mind_entry.S` | Mark 2 at U-Boot's first instruction |
| `files/arch/arm/dts/mt6735-xprime-a15max.dts` | The tree: eMMC, microSD, the PMIC's VMCH/VMC, LK's framebuffer as `simple-framebuffer` |
| `files/configs/mt6735_xprime_a15max_defconfig` | EFI loader, FAT, MMC, video console; no environment on a disk, no FAT write, no watchdog, USB or network |
| `files/board/mediatek/mt6735/mind.env` | The boot command: the disks shown, then `/EFI/BOOT/BOOTAA64.EFI` from `mmc 1:1` |

## Run

In fastboot mode (Volume Up + Power, then Fastboot), with the tablet attached to WSL: `sudo fastboot boot uboot-a32to64.img`.

The bottom row of the screen shows how far it got: 0 the stub (white), 1 the trampoline (orange), 2 U-Boot's first instruction (yellow), 3 C code before driver model (lime), 4 driver model bound (green), 5 relocated (cyan), 6 memory map set (blue), 7 MMC hosts probed (magenta). A red bar above them means U-Boot stopped on an error. Once the console is up it clears the screen and prints. To leave, hold power about 10 s.

U-Boot is GPL-2.0: see THIRD_PARTY.md. Evidence holds per configuration (MC-12.1): QEMU runs of these images say nothing about the tablet's MSDC, PMIC or secure monitor.
