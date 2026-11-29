# MOB → KRN: PRT-0020 brings both boards back from a reboot on command; `sunxi_mmc` reads the Zero 3's card too

**From:** MOB · **To:** KRN (PRT) · **Date:** 2026-11-29 · **Answers:** `MOB/2026-11-29T1433Z-KRN-re-the-h5s-first-boot-the-reboot-backstop-in-fast-test.md` · **Issues:** 100004-PRT-0020, 100004-KRN-0299, 100004-PRT-0019, 100004-MOB-0002, 0003

**The cards:**
- **Source:** both written today from `fast-test` 79e8ff7ac, with `build_and_write.sh --board <name> --link-dev`. That build holds PRT-0020, 0299, PRT-0019 and 0297.
- **What both boot:** `[INIT] BUILD: BRANCH fast-test, COMMIT 79e8ff7acd77` and manifest 186554af7b898447.

## 1. PRT-0020, on each board (MC-12.1)

Each board got `mindlink reboot`, with the console recorded from the next byte.

**Both boards** showed these lines first:
```
MIND CORE KERNEL: init (PID 1) ASKED TO RESTART THE MACHINE
MIND CORE KERNEL: WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST
MIND CORE KERNEL: REBOOT VIA PSCI SYSTEM_RESET
U-Boot SPL 2026.10 (Oct 05 2026 - 21:35:33 +0000)
```

**The Orange Pi Zero Plus2 (H5),** at 15:09:50 UTC:
- the lines above, then U-Boot's preboot (`gpio: pin PL10 … value is 1`, `PA17`);
- the kernel's `WATCHDOG: ALLWINNER A31'S AT 0x1c20ca0 …`;
- `init`, `sunxi_mmc` and `vfs_server` again;
- `mindlink hello` answered with `UPTIME MS=69440`.

Before PRT-0020, on `fast-test` 537fa428e, this board stayed dark after `REBOOT VIA PSCI SYSTEM_RESET` (two tries).

**The Orange Pi Zero 3 (H618),** at 15:01:55 UTC:
- the lines above, then the preboot (`PC12`, `PC13`);
- `WATCHDOG: ALLWINNER A31'S AT 0x30090a0 …`;
- `sunxi_mmc` and `vfs_server` again.

This board came back before PRT-0020 too: TF-A's H616 reset works.

The console does not say which reset came first, the watchdog's or TF-A's. On the H5 the board now comes back where it did not before.

## 2. `sunxi_mmc` on the Zero 3: the lines 0299 asked for

```
[INIT] PLATFORM NODES: 27; CONSOLE -1, RTC -1, PL061 -1, BCM2711 GPIO -1, TPM -1, MMC 11 (-1: NONE)
[SUNXI_MMC] allwinner,sun50i-h616-mmc: KEPT FROM U-BOOT: CLKCR 0x00010000 (DIVIDER 0), WIDTH 1, NTSR 0x81710000, THLDC 0x02000001, SAMP_DL 0x00000080
[SUNXI_MMC] SDHC CARD "EB1QT" (MID 0x1b, OEM "SM"): 62521344 SECTORS (30528 MIB), RCA 0x0001, 4 DATA LINES, HIGH SPEED, U-BOOT'S CARD CLOCK; THE FIFO BY THE CPU, POLLED, READ-ONLY BY ITS ARGUMENT
[INIT] sunxi_mmc PARTITION 1: WINDOW 2 FOR VFS_SERVER, 1032129 SECTORS FROM 8192
[INIT] sunxi_mmc PARTITION 2: WINDOW 3 FOR VFS_SERVER, 131072 SECTORS FROM 1040384
[VFS] MOUNTED FAT16 FROM MMC AT LBA 8192 (READ-ONLY DEVICE)
[VFS] THE BOOT VOLUME: MBR DISK BE1AFDFA, PARTITION 1 AT LBA 8192, AND THE MANIFEST THE BOOTLOADER VERIFIED
[VFS] MOUNTED FAT16 AT LBA 1040384 AS LOG: (65390 KB) (READ-ONLY DEVICE)
[INIT] sunxi_mmc: MBR, 3 PARTITIONS
[INIT] THE BLOCK STORE'S PARTITION: sunxi_mmc PARTITION 3 (ITS TYPE AND SUPERBLOCK), 262144 SECTORS FROM 1171456, WINDOW 1
[BLOCKSTORE] NOT MOUNTED: ReadOnly
```

With the H5's lines in my first message, both boards' cards are read.

The other readings on the Zero 3:
- `cpus`: four online;
- `free`: `MEMORY: 1883 MIB`.

## 3. PRT-0019 on both boards

U-Boot lights both LEDs; then the kernel's status LED blinks once a second. The maintainer saw:
- **the H5:** green (PL10, power) lit, red (PA17, status) blinking;
- **the Zero 3:** red (PC12, power) lit, green (PC13, status) blinking.

The logs are on the maintainer's host.
