# 100004-MOB-0005 — The Allwinner MMC controller: the microSD on both boards, the H5's eMMC

**Type:** driver (the phone's own chip) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-13: the H5's eMMC identified and read only on a bench release, nothing written; init's part asked of KRN; the test partition's write waits for the maintainer's word) · **Blocked by:** for a run on a board, `init`'s part, asked of `KRN` (below); a board that boots: [0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done) did on 2026-11-29 (a card of `fast-test`), [100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done) not yet · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md); [100000](100000-a-phone-the-pinephone-first.md), stage 2 (the phone's microSD and eMMC) · **Constitution:** MC-1.5, MC-2.3, MC-4.1, MC-12.1, MC-12.3

## Problem

Once the loader has run, MIND Core on a board has no disk:
- the boot images are in memory, and the system runs;
- but the log is not kept, `link`'s `put` has nowhere lasting to write, and a release cannot reach a slot;
- the boards have no PCIe, no VirtIO and, until `usb_host` drives their EHCI, no USB storage.

The Orange Pi Zero 3's first boot (2026-11-29, 100004-MOB-0003) shows it: `[VFS] THE BOOT VOLUME (MBR DISK BE1AFDFA, PARTITION 1 AT LBA 8192) IS ON NO BLOCK DEVICE: NONE MOUNTED`.

**The controller** is the same IP block on the A64, the H5 and the H618 (Linux's `sunxi-mmc`), at different addresses:
- the H5 and the A64: mmc0 0x01C0F000, mmc1 0x01C10000, mmc2 0x01C11000;
- the H618: mmc0 0x04020000.

It moves data through its FIFO, read and written by the CPU, or by its own DMA (IDMAC) through a descriptor list.

## Plan

1. **A service, `sunxi_mmc`,** serving `block.wit` as the other block drivers do. Its parts:
   - **binding:** by the node's `compatible` (`allwinner,sun50i-a64-mmc`, `…-emmc`, `allwinner,sun50i-h5-mmc`, `allwinner,sun50i-h616-mmc`), its registers lent by `init` ([100000-KRN-0171](../issues-done/100000-KRN-0171-platform-devices-from-the-device-tree.done)). Its interrupt is not: the kernel lends SPIs 0 to 15 only, and the slots' lines are SPI 35 (H618) and 60 to 62 (H5). So every status is polled;
   - **the card:** found and set up (CMD0, CMD8, ACMD41, CMD2, CMD3, CMD9, CMD7, a 4-bit bus, high speed where the card says so); the eMMC with its own sequence and an 8-bit bus;
   - **transfers:** first through the FIFO by the CPU (PIO), which needs no DMA region; each with a deadline, a failure answered as `io` (000-KRN-0228's `Outcome`). By IDMAC from DMA memory the kernel gives later, when the CPU's time or the speed is a reason;
   - **the clock:** as U-Boot left it, with the card's clock divided in the controller itself. A clock the controller cannot set itself waits for the clock controller's service, a later task.
2. **What `init` needs** (a `KRN` request, below): the service started for the SD slot's node, the boot disk found by its identity as on x86, the store's partition.
3. **Tests:**
   - host tests of the command sequence against a model of the controller and the card;
   - on each board, a file written to the card read back after a reboot;
   - on the H5, the eMMC read, and written only in a partition this test made.

## Acceptance criteria

- **On both boards:** the system log kept on the card across a reboot, and a release put over the link taken up from a slot.
- **On the H5:** the eMMC's size and identity read; a block written and read back in a test partition.
- **What is not tested** is listed: SDIO, UHS speeds, the A64 itself (MC-12.3).

## Read for this task

Written from these descriptions; no code is taken, so THIRD_PARTY.md is unchanged:
- **Linux v6.12,** `drivers/mmc/host/sunxi-mmc.c` (GPL-2.0-or-later; fetched from `raw.githubusercontent.com/torvalds/linux/v6.12/…`, SHA-256 `1e2e6b5ffdbccbec7427d7a5c9648f2dcddbb4697b8b1c0d9d90193c350871ba`):
  - the registers and their bits;
  - the controller's reset;
  - the clock change: the card clock off, the update-clock command, DAT0 masked on the A64's and the H616's SD controllers;
  - the new timing mode, which every controller of these SoCs uses;
  - each SoC's configuration: `sun50i_a64_cfg` for the H5's `-mmc` too, through its second compatible;
  - the error bits, and the stop sent by hand after a failed transfer.
- **U-Boot v2026.10** (the boards' own, `~/.cache/mind-board-uboot/src/u-boot-v2026.10`; GPL-2.0+):
  - `drivers/mmc/sunxi_mmc.c` and `drivers/mmc/sunxi_mmc.h`: the FIFO at 0x200 on the A31's generation and later, the transfer by the CPU, the H616's read threshold (THLDC), the clock U-Boot leaves (its module clock set to the card's rate, the controller's divider 0);
  - `arch/arm/include/asm/arch-sunxi/mmc.h` only declares `sunxi_mmc_init`;
  - `drivers/mmc/mmc.c` and `include/mmc.h`, to check the CSD's fields and CMD6's status bits against the decoding here.
- **The SD Physical Layer Simplified Specification:** the command sequence, R1, R3, R6 and R7, the OCR, the CID, the CSD 1.0 and 2.0, and CMD6's status, as this session knew them. They were not read from the document in this session; the CSD's and CMD6's bit positions agree with U-Boot's `mmc.c`.
- **The board:** U-Boot's own tree of the Zero 3 (`u-boot.dtb` of the build `v2026.10-v2.15.0-s4`) lists 27 nodes to lend, 9 of them sharing a page. That is what the board's kernel printed on 2026-11-29. The SMHC0 is node 11, `allwinner,sun50i-h616-mmc` at 0x04020000 (0x1000 bytes), line SPI 35, a page of its own. The board's link answered `hello`, `log` and `sh irqs` (lines 1 to 15 only); nothing else was sent to it.

## Progress (2026-11-29)

**Made:** `sunxi_mmc/`, a new crate in `02_build.sh`'s list.
- **`host.rs`, the controller.** It is generic over its registers and its clock, so the host tests drive it.
  - **The start:**
    - it reads what U-Boot left: CLKCR, WIDTH, NTSR, THLDC and SAMP_DL;
    - it resets the controller (soft, FIFO and DMA resets, within 250 ms);
    - it writes those registers back, and gives the FIFO to the CPU (GCTRL bit 31): no DMA, no interrupt, IMASK 0, the longest timeouts (TMOUT `0xFFFFFFFF`).
  - **The card clock:** the module clock U-Boot left, divided in the controller (CLKCR's divider, by 2n). It is stopped and taken again by the update-clock command, with DAT0 masked, START cleared within 750 ms.
  - **A command:**
    - RINT is cleared first; for data, the FIFO is reset, then BLKSZ and BYTCNT are set;
    - the words go through the FIFO, as many at once as STATUS shows;
    - then COMMAND_DONE is awaited within 1 s, and DATA_OVER (or AUTO_COMMAND_DONE after several blocks) within 2 s and 10 ms a block;
    - DAT0's busy, after a write or an R1b response, is awaited within 2 s.
  - **A wait:** it reads the clock every 64 polls; past 2 ms without progress, it sleeps a tick between readings.
  - **A failure:**
    - the controller's error bits (RINT), a deadline passed, or the card's R1;
    - the controller is reset and set as before, and a transfer of several blocks is stopped with CMD12;
    - the request is answered `io`. Each kind of failure is said once in the log, with CMD, ARG, RINT, STATUS and RESP0.
- **`card.rs`, the SD card.**
  - **The set-up:**
    - one data line, 400 kHz or less (U-Boot's divider times 65: a module clock up to 52 MHz);
    - CMD0 with the 80 clocks, CMD8; no answer is an SD 1.x card, which then gets no HCS;
    - CMD55 and ACMD41 every 10 ms until ready, within 2 s; CMD2 (the CID); CMD3, asked again for an RCA of 0; CMD9 (the CSD); CMD7, a locked card refused;
    - ACMD6 to four lines where U-Boot had four; CMD16 (512);
    - then half U-Boot's card clock, the default speed's;
    - for an SD 2.0 card whose CSD has class 10: CMD6's query, asked again while busy, and its switch to high speed. Only then is U-Boot's own divider back.
  - **Why a new set-up and not U-Boot's card as it was:** after U-Boot the card is selected with an RCA only U-Boot knew, and the CSD (the capacity) is read only in stand-by. CMD0 brings it back to one line at default speed, so ACMD6 and CMD6 set it up again.
  - **The capacity:** from the CSD 1.0 or 2.0. SDUC (CSD 3.0, past 2 TiB) is refused.
  - **The name:** the CID's product name, as `block.wit`'s model (`SDHC CARD SN64G`).
  - **The data:** CMD17/18 and CMD24/25, the controller's own CMD12 after several blocks; SDSC addressed by bytes, SDHC and SDXC by blocks.
    - A request past the card fails before it is sent (`invalid`).
    - An error bit in R1 fails a request, but not OUT_OF_RANGE, which a card may say after several blocks that end at its last.
- **`main.rs`, the service:**
  - its registers in SLOT_DEV0, its page checked to reach the FIFO;
  - arguments: the node's compatible string, and `ro` for an instance that only reads;
  - an eMMC's controller (`-emmc`) refused, its sequence not written;
  - a write-protected card (the CSD's bits) is read-only;
  - a flush has nothing to empty: the card's cache is off unless a host turns it on;
  - the kind it answers is 7, after NVMe's, until `KRN` names it (below).
- **The docs:** the boards' profiles and `docs/boards/allwinner-first-boot.md` say that the driver exists and is not started yet.

**Tested** (LEG9's WSL2):
- `tests/sunxi_mmc_host.rs`, 24 tests, in `scripts/host_tests.sh`. A model of the controller and an SD card behind it, left as U-Boot leaves them: four lines, high speed, a module clock for 50 MHz. The model answers no identification command above 400 kHz, no data above 25 MHz before high speed, and no data on a bus width the card was not set to, and a soft reset clears its settings. The tests:
  - the sequence and each step's clock and width; what U-Boot left written back;
  - an SDHC, an SD 2.0 SDSC and an SD 1.x card (byte addressing, no HCS, default speed);
  - a card without high speed; a switch that never answers; a busy switch asked again;
  - U-Boot's single line kept; an RCA of 0 asked again; a locked card refused; SDUC refused;
  - 128 sectors and one written and read back, and the card's last sector; nothing past the card sent; never a word into a full FIFO;
  - **the deadlines:** an empty slot fails at once; a card never ready fails at 2 s; a reset that never ends fails at 250 ms; a command that never ends fails at its data deadline, sleeping as it waits, and the next command works; a write whose busy never ends fails at 2 s;
  - a data CRC error, answered as a failure, then CMD12 after several blocks and none after one;
  - an address error in R1 fails a write; OUT_OF_RANGE after the last four sectors does not fail their read;
  - each kind of failure said once; the wait's spin and its sleeps;
  - the CSD's capacity (1.0 with READ_BL_LEN 9 to 11, 2.0, its largest, 3.0 refused) and its write protection; the CID's name;
  - the compatible strings; the H618's and the H5's trees from Linux v6.12: each slot a page of its own, its line past SPI 15.
- Builds: `ARCH=aarch64 bash ./02_build.sh` and `bash ./02_build.sh`. The full `scripts/host_tests.sh`.

**None of this is evidence for a board** (MC-12.1): the model is written from the same descriptions as the driver. QEMU has no Allwinner MMC controller (`virt` has none; the CI group under U-Boot reads its disk through VirtIO), so there is no QEMU evidence for the hardware part either.

**Not done, not tested:**
- **A run on a board:** `init` does not start the driver yet (below).
- **The H5's eMMC:** identified and read only since 2026-12-13 (below); eight lines, CMD6 and any write not done.
- **IDMAC:** not used; PIO costs the CPU's time for each word.
- **Card detection:** the slot's CD pin is a GPIO (PF6 on the Zero 3), and no pin service reads it here. A card taken out shows as failed requests; a card put back is not found again until the driver restarts.
- **Never used:** SDIO (the H5's mmc1, its Wi-Fi), UHS speeds and 1.8 V, the card's cache, ACMD23, CMD13 between requests.
- **Not tested:** the A64 itself, and the H5 at all (MC-12.3).

## Asked of `KRN` (init's part; for the run on the board)

The driver needs no ABI call that does not exist: one node's registers (`PLATFORM_MMIO`, 100000-KRN-0171) and its endpoint. What `init` and the ABI need:
1. **`common/abi.rs`:**
   - `sunxi_mmc` in `BOOT_SERVICES`, and `sunxi_mmc.elf` in `BOOT_FILES` (`BOOT_IMAGES` 53 to 54), starting before `vfs_server` as the other block drivers do. Where it goes with `BOOT_PREFIX_IMAGES` is `KRN`'s choice. `02_build.sh` already builds it on this branch;
   - `BLOCK_KIND_MMC = 7`, after `BLOCK_KIND_NVME`. The driver answers 7 already (`sunxi_mmc/src/main.rs`, `KIND_MMC`) and takes the name once it exists.
2. **`init/src/hardware.rs`, `Nodes` and `platform_nodes()`:** the first node whose compatible is `allwinner,sun50i-h616-mmc`, `allwinner,sun50i-h5-mmc` or `allwinner,sun50i-a64-mmc`, kept with that string, and named on the `[INIT] PLATFORM NODES` line (`MMC i`).
   - It is mmc0, the SD slot, in both boards' trees: node 11 in U-Boot's tree of the Zero 3 (9 in Linux's), node 4 in Linux's tree of the H5.
   - Only the first: the H5's mmc1, the second `-h5-mmc`, is its Wi-Fi's SDIO, not a memory card. The `-emmc` nodes are for a later instance.
3. **`init/src/main.rs`, a spawn arm, as the `gpio` and `tpm` nodes have:**

   ```rust
   // The SD slot's node (100004-MOB-0005): its registers by their page; its line is past the kernel's SPI 15, so the
   // driver polls, and it moves data through the FIFO, so no DMA region. Its argument is the node's compatible string.
   "sunxi_mmc" => {
       let (node, compatible) = self.nodes.mmc.ok_or(Error::NotFound)?;
       grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
       grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
       let _ = core::fmt::Write::write_str(&mut args, compatible);
   }
   ```

   - For a first boot that does not write the boot card, `" ro"` after the compatible string makes the instance read-only.
   - The `HOLDS` row: "the SD slot's registers (its device-tree node); polled, no line, no DMA".
4. **`init/src/main.rs`, the boot volume and the store:**
   - `"sunxi_mmc"` in the `vfs_server` arm's list of drivers (after `"nvme"`), so that `vfs_windows` reads the card's MBR and the boot volume gets its window. On the Zero 3 that is MBR `BE1AFDFA`, partition 1 at LBA 8192, then `MIND LOG`;
   - `"sunxi_mmc"` in `STORE_DRIVERS`, for a store's partition on the card.
5. **`vfs_server`:** `BLOCK_KIND_MMC` named `"MMC"` in `device_name` (`main.rs`) and in `installer.rs`'s bus names.
6. **The docs:** README's table of what each service holds, and `docs/profile/aarch64`'s TCB, as for the other drivers.

## The first run on a board

- **From the DRV owner session:** this request sent to `KRN`. Then a card built of `main`, or of the bench's branch with this branch and `KRN`'s change merged, with `--link-dev`, so that a later `sunxi_mmc` can be put with `mindlink replace` without a new card.
- **From the maintainer:** that card written and put into the Zero 3, the board powered on. Nothing at the board after that: its log is read over the link.
- **What its log should show:**
  - `[SUNXI_MMC] allwinner,sun50i-h616-mmc: KEPT FROM U-BOOT: …`;
  - `[SUNXI_MMC] SDHC CARD "…" …: … SECTORS, …, 4 DATA LINES, HIGH SPEED, U-BOOT'S CARD CLOCK`;
  - then `vfs_server` mounting the boot volume instead of `IS ON NO BLOCK DEVICE`.
  - A failure names its step and the registers, which is what the next version is written from.
- **The criteria's runs after that:** the log kept across a reboot, a file put over the link and read back after a reboot.

## Writes on the Zero 3 (2026-11-29, evening)

- **The card:** written by the maintainer from `fast-test` d764b730f with `--board orangepi-zero3 --link-dev --mmc-write` (100004-LNK-0054). Its `link.conf` is `baud=115200 run dev uart mmc-write`.
- **The connection:** the Zero 3 on COM3, an FTDI at 115200, `mindlink` on LEG9 (Windows 11).
- **`sunxi_mmc` without ` ro`:** its card line no longer says `READ-ONLY BY ITS ARGUMENT`. `vfs_server` gives `MOUNTED FAT16 FROM MMC AT LBA 8192 (DEVICE WRITABLE)` and `MOUNTED FAT16 AT LBA 1040384 AS LOG:`.
- **A 64 KiB file** went over the link with `mindlink put`, 7.0 s at 9.3 KB/s, SHA-256 81af4dc6…. `stat` and `get` gave the same bytes, compared with `cmp`.
- **Kept across a reboot:**
  - after `mindlink reboot`, the board answered again about 20 s later;
  - `stat test64k.bin` gave the same 65536 bytes and SHA-256;
  - the log said `[VFS] LOG: THIS BOOT'S SYSTEM LOG GOES TO LOG:boot0002.log`, so the first boot's `boot0001.log` is on the card;
  - `[INIT] HARDWARE REPORT: log:hw0002.txt, 5331 BYTES`.
- **Left of the criteria:**
  - the same on the H5;
  - a release taken up from a slot: these cards have no slots;
  - the H5's eMMC.

## The H5's eMMC, read only (2026-12-13)

**Made:** `sunxi_mmc/src/emmc.rs`, the `-emmc` controllers' path (`allwinner,sun50i-h5-emmc`, `allwinner,sun50i-a64-emmc`).
- **Read-only, whatever the arguments:** the eMMC may hold the vendor's system. Every command passes `emmc::Guard`, which lets through only CMD0 (argument 0), CMD1, CMD2, CMD3, CMD7, CMD8 (512 bytes read), CMD9, CMD13, CMD16, CMD17 and CMD18, and never data towards the device. No CMD6, so one data line and the legacy timing; no CMD24/25, erase, lock or partition setting. The service answers every write `range`.
- **What U-Boot left:** read before any write, with GCTRL and TMOUT. The controller is not driven, and nothing written to it, when TMOUT reads 0 (its reset value is 0xFFFFFF40: the registers read as zeros). NTSR's bit 31 says the timing mode, which is kept as U-Boot left it: set on the H5's mmc1 (0x81710000, 100004-MOB-0015), clear on its mmc2, which U-Boot's SPL left in the old mode with eight lines (seen 2026-12-13; at first taken for an unclocked controller, fb317fc0b). The clock controller stays init's.
- **The sequence:** the controller reset, DAT0 not masked (Linux's `sun50i_a64_emmc_cfg`), one line at 400 kHz or less; CMD0, CMD1 with 2.7-3.6 V and sector mode every 10 ms within 2 s, CMD2, CMD3 giving RCA 1, CMD9, CMD7, CMD8 (the EXT_CSD), CMD16; then half U-Boot's module clock (26 MHz from 52, 12 MHz from 24).
- **The size:** SEC_COUNT for a sector-mode device, the CSD for a byte-mode one.
- **The log:** the controller's state, one identity line (the CID's name, manufacturer, OEM, package, revision, serial and date; sectors and MiB; the EXT_CSD's revision, device type, boot and RPMB partitions, PARTITION_CONFIG), sector 0's MBR entries or, behind a protective MBR, sector 1's GPT header, and whether sector 16 holds an Allwinner boot program (`eGON.BT0`).

**Tested** (LEG9's WSL2): `tests/sunxi_emmc_host.rs`, 13 tests against a model of the controller and an eMMC left as U-Boot leaves them (eight lines, its module clock). They cover:
- the sequence, its clocks and its one line;
- the CID's and the EXT_CSD's decoding;
- reads by sector and by byte address;
- that no command that writes reaches the model, the guard's refusals of every other command, and nothing ever written into the FIFO or the reset line;
- the deadlines: never ready, no device, a reset that never ends, a stuck read;
- a locked device and a size of 0 refused;
- the rule on what U-Boot left;
- the first sectors' tables.

Each check was seen failing under a mutation of its code. None of this is evidence for the board (MC-12.1).

**Not done:**
- `init` starts no instance on the eMMC's node (asked of `KRN`);
- nothing has run on the H5.


### Board run on the H5, 2026-12-13 (MC-12.1)

**The H5's eMMC identified and read, nothing written.** On bench release **202612130947** (`claude/MOB-h5-bench-1213` 5d56be108: exact `main` 7ffb81e37 with the eMMC branch, the DRV-0125 loop and the DRV-0124 volume keys), slot B confirmed (the driver's commits 8420222b9 and fb317fc0b, and init's bench-only 2a715393b, which starts `sunxi_mmc#1` on mmc2 always `ro` and in no list of the system's disks):
- U-Boot left mmc2 `CLKCR 0x00010000 (DIVIDER 0), WIDTH 2` (eight lines), `NTSR 0x00000000` (the old timing mode), `GCTRL 0xa0000000`, `TMOUT 0xffffff40`. The first bench release (202612130903) took NTSR 0 for an unclocked controller and drove nothing; fb317fc0b keeps the old mode instead.
- `eMMC "8WPD3R" (MID 0x15, OID 0x00, BGA, REVISION 0.0, SERIAL 0x439d64fa, MADE 2017-03): 15269888 SECTORS (7456 MIB), SECTOR-ADDRESSED; EXT_CSD REV 7 (5.0), CARD_TYPE 0x57` (the rest of that line was cut by the log's 200-byte record; 6cd3a8336 splits it).
- Sector 0: an MBR, disk signature 0, three entries: type 0B, active, 6873088 sectors from 8462336 (3356 MiB); type 06, 32768 sectors from 73728 (16 MiB); type 05 (extended), 8355840 sectors from 1. Sector 16: an Allwinner boot program (`eGON.BT0`). That is the vendor's Allwinner layout (boot0 at 8 KiB, a 16 MiB FAT boot resource, a FAT32 user area and an extended partition), most likely its Android; its files were not read.
- No write, switch or erase command left the driver: its guard lets only CMD0, 1, 2, 3, 7, 8, 9, 13, 16, 17 and 18 through, and its block service answers every write `Range`.
Criterion 2's first half (size and identity read) is met on the H5; its second half (a block written and read back in a test partition) waits for the maintainer's word on the vendor's system, as the brief says. `init`'s part is asked of `KRN` (the commit above is bench-only).

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [000-DRV-0064](../issues-done/000-DRV-0064-ata-and-ahci-waits-with-a-deadline.done) (deadlines in block drivers), [100000](100000-a-phone-the-pinephone-first.md).
