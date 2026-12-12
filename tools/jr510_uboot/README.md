# U-Boot for the POCO C40, from boot_a (100005-MOB-0027)

The phone's bootloader (JLQ's EDK2 UEFI) starts only Android boot images, and it refuses `fastboot boot`. `uboot-jr510.img` is a header-v3 boot image whose gzip'd "kernel" is mainline U-Boot. Written to `boot_a`, it is started at EL2 at 0xC0080000 with the bootloader's device tree in x0, after the stock TF-A. U-Boot then:

- keeps DRAM, clocks, the PMIC and the display as the bootloader left them;
- takes the memory and the reserved ranges from the tree in x0. The no-map ranges are left out of its MMU map. Every range is kept out of its allocator and out of the EFI memory map, and is passed on in the OS's tree;
- draws its console on the Mali-D32's layer 0 at 0xA0000000 (720x1650, XRGB8888) as a `simple-framebuffer`, which also gives EFI a GOP;
- reads the keys and writes the reboot reason through the PM6125 PMIC over SPMI;
- reads the microSD card (sd0, 0x34456000) with a small glue for its Synopsys host. It never drives the eMMC host and cannot write any card (`CONFIG_MMC_WRITE` off);
- starts `/EFI/BOOT/BOOTAA64.EFI` from the card's first partition. If there is none, it goes back to fastboot by itself.

## Build

```sh
tools/jr510_uboot/build.sh --out /tmp/jr510        # needs git, aarch64-linux-gnu-gcc, U-Boot's host tools' dependencies
```

It fetches U-Boot v2026.10 into `~/.cache/mind/jr510-uboot` (never into this repository) and applies `mind.patch`. It copies `files/` over the tree, builds `jr510_frost_defconfig` and checks `u-boot.bin` against the recorded SHA-256. Then `tools/jr510_probe/build.py --uboot` wraps it as `uboot-jr510.img`.

| File | What it is |
|---|---|
| `mind.patch` | The target `TARGET_JR510` and the SD glue's place in U-Boot's Kconfig and Makefiles |
| `files/board/jlq/jr510/jr510.c` | Memory and reserved ranges from the bootloader's tree, the MMU map, the marks, the OS tree's fixups; the commands `mind_info`, `mind_sd`, `mind_countdown`, `mind_fastboot` |
| `files/board/jlq/jr510/mind_entry.S` | U-Boot's first instructions: x0 kept, mark 0 painted |
| `files/board/jlq/jr510/mind.env` | The boot script: the keys, the microSD, MIND's loader, back to fastboot |
| `files/drivers/mmc/jlq_sdhci.c` | The microSD host: the card clock from top_crg, the gates and reset in hblk, the supplies PM6125 L22 and L5, the PHY's delay line |
| `files/arch/arm/dts/jr510-frost.dts` | U-Boot's tree: the framebuffer, PSCI, the CPUs, the timer, the GIC, the SPMI arbiter and PM6125, the microSD host; the UART (disabled) |
| `files/configs/jr510_frost_defconfig` | EFI loader, FAT, MMC read-only, video console, SPMI, PMIC keys; no environment on a disk, no network, no watchdog |
| `qemu_check.py` | Runs `u-boot.bin` in QEMU `virt` at EL2 and saves its screen as a PNG |

## Run

With the phone in fastboot (Power + Volume Down from off, about 10 s), attached to WSL:

```sh
sudo fastboot flash boot_a /tmp/jr510/uboot-jr510.img && sudo fastboot reboot
```

The bottom row of the screen shows how far U-Boot got before its console: 0 first instruction (white), 1 C code (orange), 2 the bootloader's tree read (yellow), 3 memory set (lime), 4 relocated and driver model up (green), 5 reserved ranges kept (cyan), 6 the MMC layer up (blue). A red bar above them means U-Boot stopped on an error. Once the console is up it clears the screen and prints.

The script waits 5 s, probes the microSD host and looks for `/EFI/BOOT/BOOTAA64.EFI` on `mmc 0:1`. If it finds none, it shows its facts (`mind_info`), counts down 60 s and resets into fastboot. It writes the reboot reason 3 ("bootloader", as the stock kernel's `jlq-poweroff.c` does) to PM6125 0x6140, which the stock bootloader reads at start. Volume Down at any time does the same at once. If the reason still reads 3 when U-Boot starts, the bootloader did not act on it, and the automatic return stays off so that the phone does not loop.

**The way back to Android:** write the stock `boot.img` of MIUI V13.0.17.0.RGFRUXM (MD5-checked from Xiaomi's CDN) to `boot_a`. Nothing else is changed.

U-Boot is GPL-2.0: see THIRD_PARTY.md. Evidence holds per configuration (MC-12.1): a QEMU run says nothing about the phone's SPMI arbiter, SD host or bootloader.
