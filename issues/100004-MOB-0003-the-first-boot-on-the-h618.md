# 100004-MOB-0003 — The first boot on the Orange Pi Zero 3 (H618, 2 GiB)

**Type:** porting (a board) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open · **Blocked by:** [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md) (the card, with U-Boot built from source for this board); the board wired to a host ([issues-human, section 14](../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench)); the kernel session's answer (100004's message to `KRN`) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.3, MC-12.1, MC-12.3

## Problem

The H618 has the H6/H616 layout:
- the GIC at 0x03021000;
- UART0 at 0x05000000, with UART1 to UART5 in the same page;
- the AXP313a on R_I2C.

Its 2 GiB are the PinePhone's smaller memory. Its first boot is the same as the H5's (100004-MOB-0002), with a second layout and four times the memory.

## Plan

1. **On the host:** the board's tree (Linux's `sun50i-h618-orangepi-zero3.dts`) through `common/fdt.rs`'s host tests. This is `PRT`'s, asked in 100004's message.
2. **In QEMU:** `virt` under U-Boot's UEFI with `-m 2G`, highmem off, as the board's memory ends below 4 GiB.
3. **On the board:** as 100004-MOB-0002's step 3, and also:
   - the memory the kernel takes from the UEFI map, against the 2 GiB (U-Boot and TF-A keep some);
   - whether U-Boot's SPL leaves the AXP313a's DCDC outputs as the DRAM needs them. The system does not touch the PMIC until 100004-MOB-0007.

## Acceptance criteria

- **The board boots to the shell or `link`** with four CPUs and its memory, and reboots on command.
- **Its log and configuration** are kept in this issue's progress (MC-12.1).

## Progress (2026-11-10)

- **The same stop at EL2** as on the H5 (100004-MOB-0002's progress): TF-A for the H616 also hands over to U-Boot at EL2.
- **Without a GOP:** this board's U-Boot has no video, so the loader finds no GOP. In QEMU under U-Boot without a display device the system reached `MIND>`.
- **The card:** 100004-MOB-0001's `dist/boards/mind-orangepi-zero3.img`.

## The first boot (2026-11-29): MIND Core on the Orange Pi Zero 3, from a card built of `fast-test`

**The configuration:**
- the Orange Pi Zero 3, H618, 2 GiB, with its expansion board (two USB, IR, audio out, microphone);
- the card written by the maintainer with `./build-and-write.sh --board orangepi-zero3 --link 4`, built from
  `fast-test` 5bf3e32b1. That is `main` with branches not yet gated, so this is no evidence for `main` (AGENTS.md
  section 4) until the same is seen on a card built of `main`. The card's image `mind-orangepi-zero3.img` has
  SHA-256 `26f0ec55b3b550d3…`;
- the console: an FTDI FT232R (0403:6001) on the debug header, COM3 on LEG9, at 115200.

**The console's lines** (kept in full by MOB):
- `U-Boot SPL 2026.10`, `DRAM: 2048 MiB`, `Trying to boot from MMC1`, `BL31: v2.15.0`, `Detected Allwinner H616 SoC (1823)`;
- U-Boot proper, its preboot `gpio: pin PC13 (gpio 77) value is 1` (100004-MOB-0014), the countdown;
- our loader: `BOOT: THE LINE: 16550 AT 0x5000000, FROM THE DEVICE TREE`, `MANIFEST … VERIFIED, 47 IMAGES CHECKED`,
  `KERNEL AND 46 SERVICES READ`, `NO GRAPHICS OUTPUT: STARTING WITHOUT A SCREEN`;
- the kernel:
  - `BOARD FROM THE DEVICE TREE: GICV2 … UART=0x5000000 16550 SHIFT 2 WIDTH 4 … TIMER PPI 27 CPUS 4 PSCI SMC`;
  - `WATCHDOG: ALLWINNER A31'S AT 0x30090a0, A RESET AFTER 16 S WITHOUT THE BOOT CPU'S TICK`;
  - `INIT STARTED`;
- `init` READY at 0.33 s. Then the console is the link's (`NO SERIAL LINE: THE CONSOLE UART IS THE LINK'S`).

**Through the link** (Windows' `mindlink --baud 115200 COM3`):
- `hello`: `"MIND Core link", protocol 1`;
- `sh cpus`: CPUs 0 to 3, each `ONLINE=true`;
- `sh free`: `MEMORY: 1883 MIB, 38 MIB IN USE`;
- `sh physmap`: the map from 0x40000000;
- `sh time`: `TSC HZ=24000000`;
- `reboot`: `restarting`, and 27 s later the board answered with `UPTIME MS=27420` and `init` READY again.

**Not yet:**
- the boot volume is mounted from nothing, because no driver serves the card (`[VFS] THE BOOT VOLUME … IS ON NO BLOCK
  DEVICE`), which is 100004-MOB-0005;
- the compositor, with no framebuffer, exits and is quarantined over and over (told to KRN).

This issue's criteria are met on that build: four CPUs and the memory, the link, a reboot on command. The issue is
closed once a card built of `main` shows the same.

**The card from `fast-test` 79e8ff7ac** (`--link-dev`, written the same afternoon): what was missing above is there now.
- **The card, read:**
  - `sunxi_mmc` read the card: `SDHC CARD "EB1QT" (MID 0x1b, OEM "SM"): 62521344 SECTORS … 4 DATA LINES, HIGH SPEED`.
  - `vfs_server` mounted the boot volume, `THE BOOT VOLUME: MBR DISK BE1AFDFA …`, and `log:`, both read-only.
  - The store's partition was found, and refused for writing (`[BLOCKSTORE] NOT MOUNTED: ReadOnly`), as `ro` asks.
- **No compositor without a screen** (100004-KRN-0297): `[INIT] compositor NOT STARTED: NO SCREEN`.
- **The LEDs:** both lit by U-Boot (`gpio: pin PC12 (gpio 76) value is 1`, `PC13 (gpio 77)`). Then the status LED blinks with the tick (PRT-0019). The maintainer saw the red (PC12) lit and the green (PC13) blinking.
- **The reboot on command,** with 100004-PRT-0020: `WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST`, `REBOOT VIA PSCI SYSTEM_RESET`, then SPL and MIND again.
- **`cpus` and `free`:** four online, `MEMORY: 1883 MIB`.
- **A slow link once, not seen again.** During 100004-LNK-0052's run, at about 52 min of uptime, `link` answered hellos later than a 562 ms try, and `mindlink sh time` took 12 s. After a reboot it answered at once.
  - On the next boot, 25 checks a minute apart, from 48 to 73 min of uptime, each `sh time` took 0.26 to 0.31 s.
  - The cause is not known. The log of the slow run was not kept at the moment it was slow. A watch that keeps `cpus`, `ps` and the log when an answer takes over 3 s is in `~/.local/share/mind-bench/logs-2026-11-29/`.

**USB, first seen (2026-11-29, the card from `fast-test` d764b730f):** with 100004-KRN-0302 and 100004-DRV-0067 phase 1, `init` started `usb_host` for the board's EHCI.
- `[USB] EHCI 0: A PLATFORM NODE'S REGISTERS, NOT ON PCI`, `1 PORTS`, `1 COMPANION CONTROLLERS OF 1 PORTS EACH`.
- The maintainer's keyboard-and-mouse dongle on the USB-A socket:
  - `EHCI 0 PORT 1: CONNECTED (PORTSC 00001801)`;
  - then `A FULL-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER (PORTSC 00003002)`.
- The companion's driver, OHCI, is DRV-0067's phase 2. Until it exists, the dongle does not type.

## Related

[100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done), [100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md), [100004-MOB-0008](100004-MOB-0008-memory-and-ipc-on-the-boards.md), [100004-PRT-0014](100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md) (the kernel leaving EL2, in `main`; no longer a block).
