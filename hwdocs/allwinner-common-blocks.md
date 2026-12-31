# Allwinner blocks the H5 and the H616 share: SMHC, EHCI/OHCI, the A31 watchdog, TWI, SPI

**Scope:** what MIND Core's drivers met on the maintainer's Orange Pi Zero Plus 2 (H5) and Orange Pi Zero 3 (H618), 2026-11-29 to 2026-12-13, with U-Boot v2026.10 and TF-A v2.15.0 from `scripts/boards.toml`. The SoCs' own files: [allwinner-h5.md](allwinner-h5.md), [allwinner-h616-h618.md](allwinner-h616-h618.md). Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** U-Boot v2026.10's `sunxi_mmc.h` and `mvtwsi.c`, Linux v6.12's `sunxi-mmc.c` and `phy-sun4i-usb.c`, Linux 6.6.126's `i2c-mv64xxx.c` (read in a vendor SDK's copy), TF-A v2.15.0's `mi2cv.c`; the EHCI 1.0 and OHCI 1.0a specifications; MIND Core's `sunxi_mmc/`, `libmind/src/usb.rs`, `kernel/src/arch/aarch64/sunxi_wdt.rs`, `sunxi_i2c/`, `sunxi_spi/`, `spi_nor/`; the issues named. **Status words** as in [allwinner-h5.md](allwinner-h5.md).

## SMHC, the MMC controller

**Issues:** [100004-MOB-0005](../issues/100004-MOB-0005-the-allwinner-mmc-controller.md), [100004-KRN-0299](../issues-done/100004-KRN-0299-sunxi-mmc-a-boot-image-the-sd-slots-node-and-block-kind-mmc.done), [100004-KRN-0379](../issues/100004-KRN-0379-the-h5s-emmc-in-init-read-only.md), [100004-MOB-0015](../issues-done/100004-MOB-0015-wi-fi-on-the-h5-the-ap6212-over-sdio.done).

- **Registers used:** GCTRL 0x00, CLKCR 0x04, TMOUT 0x08, WIDTH 0x0C, BLKSZ 0x10, BYTCNT 0x14, CMD 0x18, CARG 0x1C, RESP0 0x20, IMASK 0x30, RINT 0x38, STATUS 0x3C, NTSR 0x5C, DMAC 0x80, IDIE 0x8C, THLDC 0x100, DRV_DL 0x140, SAMP_DL 0x144, VERSION 0x300; the FIFO at 0x200 (0x100 on the A10). The card clock is the module clock / (2 × divider), divider 0 meaning undivided. *source*.
- **How `sunxi_mmc` runs it:** the FIFO by the CPU (GCTRL bit 31), polled, IMASK 0, TMOUT 0xFFFFFFFF, no IDMAC. Resets within 250 ms; a clock update (START | CLOCK_ONLY | WAIT_DATA) within 750 ms with DAT0 masked (CLKCR bit 31); a command 1 s, data 2 s + 10 ms per block, busy 2 s. *main*.
- **What U-Boot leaves on the SD slot:** CLKCR 0x00010000 (divider 0), WIDTH 1 (4 lines), NTSR 0x81710000 (the new timing mode), THLDC 0 on the H5 and 0x02000001 on the Zero 3, SAMP_DL 0x80. The driver keeps U-Boot's card clock. *board*, both boards.
- **Throughput:** on the H5 the store's mount read 266 566 sectors in 13.5 s, about 10 MB/s by the CPU, including the store's own work (main 7ffb81e37, 2026-12-13). *board*, arithmetic.
- **The automatic CMD12's answer:** CMD bit 12 has the controller send CMD12 after the last block, and RINT bit 14 says it was sent. Linux' `sunxi-mmc.c` and U-Boot's `sunxi_mmc.c` (both `master` on 2026-12-30) read no register for the card's answer to it; Linux reads RESP0 after a CMD12 it sends itself. Whether RESP1 (0x24) holds it is *not known*: the driver logs RESP1 after its first write of several sectors ([100005-DRV-0162](../issues/100005-DRV-0162-a-cards-status-after-a-write.md)). *source*.
- **Cards seen:** the H5's SDHC (MID 0x28, OEM "BE", 62 535 680 sectors, high speed); the Zero 3's "EB1QT" (MID 0x1B, OEM "SM", 62 521 344 sectors). *board*.

### Quirks found on the board

- **The first word after a FIFO reset is lost at a slow module clock.** On the H5's mmc1 at 400 kHz, the FIFO's reset ends inside the controller after GCTRL's bit already reads clear, so a word written at once is dropped (the FIFO level stays 0) and the first CMD53 write never ends (`Deadline(Done)`, RINT 0x14, STATUS 0x1AD06, the card left in TRN). The driver now puts the first word in before the command and writes it again until the FIFO holds it, within 250 ms (7357aaf70). *board* (2026-11-30, bench), *main*, *host* (`tests/sunxi_sdio_host.rs`).
- **The first CMD5 after an SDIO reset goes unanswered at 200 kHz;** the second, 1 ms later, is answered. The driver retries every 10 ms within 50 ms (0617c36f4). *board*, *main*.
- **Card clock by timing, not by assumption:** the driver times the 80-clock initialisation sequence (CMD0 with it minus without, the shortest of four) to learn the module clock, then picks dividers for 400 kHz and 25 MHz with 25 % margin. Assuming 24 MHz on the H5's mmc1, which U-Boot actually leaves at 400 kHz, gave 1.5 kHz and 100 kHz and 9.6 s to identify. *board*, *main*.

### The H5's eMMC (branch only)

- U-Boot leaves mmc2 with CLKCR 0x00010000, WIDTH 2 (8 lines), **NTSR 0** (the old timing mode, phases set in the CCU), GCTRL 0xA0000000, TMOUT 0xFFFFFF40. *board*, release 202612130947.
- **Negative result:** the first bench release (202612130903) read NTSR 0 as "unclocked" and refused to drive the controller; the driver now keeps the old timing mode (fb317fc0b). *board*.
- **Identity:** `8WPD3R`, MID 0x15, BGA, made 2017-03, 15 269 888 sectors (7456 MiB), sector-addressed, EXT_CSD revision 7 (eMMC 5.0), CARD_TYPE 0x57. **Contents:** an MBR (disk signature 0) with a FAT32 partition of 6 873 088 sectors from 8 462 336, a FAT16 of 32 768 from 73 728 and an extended one, and `eGON.BT0` at sector 16: the vendor's Allwinner layout. Its files were not read; nothing was written. *board*, release 202612130947 (branch `claude/MOB-h5-bench-1213` 5d56be108).
- The driver's guard lets only CMD0/1/2/3/7/8/9/13/16/17/18 through, answers every write `Range` and never sends CMD6, erase or lock. It is on `claude/100004-MOB-h5-land-1213`; its landing was returned on 2026-12-16 (a conflict in `init`), so `main` refuses the eMMC's controller. *branch*, *host*.

## EHCI, OHCI and the USB PHY

**Issues:** [100004-DRV-0067](../issues/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md), [100004-KRN-0302](../issues/100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md), [100004-KRN-0303](../issues/100004-KRN-0303-a-usb-blocks-shared-page-lent-whole.md), [100004-KRN-0307](../issues/100004-KRN-0307-the-firmwares-usb-stopped-before-its-memory-joins-the-pool.md), [100004-MOB-0019](../issues/100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md); DRV-0149 on the branch `claude/100004-MOB-zero3-devices`.

- **One page per HCI:** the EHCI at +0, its OHCI companion at +0x400, the PHY's PMU at +0x800. `init` lends the page whole when its sharers are the same SoC's EHCI, OHCI or USB PHY (`PLATFORM_MMIO_WITH_SHARERS`). *main*.
- **EHCI capabilities** (both SoCs): CAPLENGTH 0x10, HCIVERSION 0x0100, HCSPARAMS 0x00001101 (one port, no port power control), HCCPARAMS 0x0000A026 (32-bit addresses, EECP 0xA0). *board*.
- **OHCI:** HCREVISION 0x10; HCFMINTERVAL 0x27782EDF; HCRHDESCRIPTORA 0x02001201 (one port, no power switching, no over-current protection); a port 0x100 empty, 0x101 with a device. *board*.
- **U-Boot leaves its controllers running** after `usb start`: the EHCI with its schedules, the OHCI operational (HCCONTROL 0x8F) with its HCCA in U-Boot's boot-services memory (0x59F54C00 on the H5, 0xBBF31F00 on the Zero 3). The kernel clears the EHCI's Run/Stop and puts the OHCI in USBRESET (HCCONTROL 0x03) before that memory joins the frame pool. After the halt: USBCMD 0x00080B00, USBSTS 0x00001008 (H5) or 0x0000100C (Zero 3). *board*, main.
- **The PHY's PMU** reads 0x00000701 at +0x800 (ULPI bypass, AHB bursts) and 0 at +0x810 (SIDDQ off); `usb_host` writes neither and relies on U-Boot's clocks, resets, PHY and VBUS. *board*.
- **PORTSC:** an empty port 0x00001000; a full-speed device on connect 0x00001801, then 0x00003002 once the port's owner bit hands it to the OHCI. *board*, Zero 3.
- **DMA:** each EHCI takes 904 KiB (128 KiB of schedules and buffers, 8 KiB of iTDs, 768 KiB of isochronous buffers); its OHCI takes 96 KiB from the tail. Below 4 GiB, uncached. `DSB SY` before each doorbell. *main*.
- **Hubs (branch):** with `main`'s 5 ms reset recovery a SmartBuy hub (05E3:0608, bus-powered) fell to full speed on the Zero 3's OHCI and its keyboard still typed; with 10 ms (bench release 202612130919) the hub held high speed, a keyboard worked through its transaction translator and a stick was read behind it. Unplugging a stick from that hub dropped the hub. *board*, *branch*.
- **VBUS:** the tree names no VBUS switch for the H5's expansion sockets; the Zero 3's USB-A socket has `usb1_vbus-supply`, switched on PC16. `usb_host` leaves VBUS as U-Boot set it. *source*.

## The A31 watchdog

**Issues:** [100004-PRT-0015](../issues/100004-PRT-0015-the-allwinner-socs-watchdog.md), [100004-PRT-0020](../issues-done/100004-PRT-0020-the-watchdog-backs-a-reboot.done).

- Both SoCs' watchdog is the A31's (`allwinner,sun6i-a31-wdt`): at 0x01C20CA0 on the H5, 0x030090A0 on the H616, 0x20 bytes. CTRL 0x10 (restart = 0xA57 << 1 | 1), CFG 0x14 (bits 1:0 = 01, whole-system reset), MODE 0x18 (bit 0 enable, bits 7:4 the interval: 0xB = 16 s, 0 = 0.5 s). *source*, *main*.
- **The kernel's order:** the interval while stopped, a restart, CFG, then enable and restart; a register that does not read back refuses the arm. It arms 16 s with its tick and feeds it every second from the boot CPU's tick (`WATCHDOG: ALLWINNER A31 AT 0x1c20ca0, A RESET AFTER 16 S…`). The watchdog's 0x20 bytes are the kernel's own, so the CCU page they sit in is never lent. *main*, *board*.
- **Seen:** with every CPU stopped before `init` on a trial boot (a kernel built with `watchdog-test`), the H5 restarted itself **16.0 s** later and fell back to its confirmed slot (2026-12-13, main 7ffb81e37); the Zero 3 did the same (release 202612130651, recorded on the branch). *board*.
- **The reboot backstop:** the kernel re-arms the watchdog at 0.5 s just before PSCI `SYSTEM_RESET`, because TF-A's reset did not come back on the H5; the SPL then appears 0.56 s after `REBOOT VIA PSCI`. *board*, main.
- U-Boot does not start the watchdog (`WDT: Not starting watchdog@1c20ca0`), so a board stopped in U-Boot stays stopped. *board*.

## TWI (I2C) and its rate

**Issues:** [100004-MOB-0006](../issues/100004-MOB-0006-i2c-and-the-h5s-sensors.md), [100004-KRN-0366](../issues/100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md); the run in the Zero 3's [profile evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md) (2026-12-13).

- `sunxi_i2c` runs the controller polled; on the Zero 3's R_I2C it found STATUS 0xF8 (idle), CCR 0x58, LCR 0x3A, and found it idle again after a reboot. *board*, release 202612130721.
- **The rate formula.** CCR holds M (bits 6:3) and N (bits 2:0). MIND uses F = 24 MHz / (2^N × (M + 1) × 10), so its M 11, N 1 (CCR 0x59) is 100 kHz. U-Boot v2026.10's `mvtwsi.c` on sunxi and Linux 6.6.126's `i2c-mv64xxx.c` for both `sun4i-a10-i2c` and `sun6i-a31-i2c` use the same 2^N formula. TF-A v2.15.0's `mi2cv.c` uses 2 << N, by which 0x59 is 50 kHz and its own 100 kHz setting is exactly CCR 0x58. *source*. So the 0x58 found at boot was most likely TF-A's (*guess*); read with MIND's formula it is 200 kHz. **Nothing measured the rate on the wire.** (The profile's "50 kHz by Linux's sun6i formula" names the wrong source: that is TF-A's formula.)

## SPI and the Zero 3's NOR flash

**Issues:** [100004-MOB-0035](../issues/100004-MOB-0035-spi-on-the-boards-and-the-zero-3s-nor-read-only.md), [100004-KRN-0368](../issues/100004-KRN-0368-the-boards-spi-buses-in-init.md); the run in the Zero 3's [profile evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md).

- **`sunxi_spi`:** GCR 0x04, TCR 0x08, CCR 0x24, TXD 0x200, RXD 0x300; a 64-byte FIFO; the module clock OSC24M /1; mode 0 at 1 MHz, polled. U-Boot leaves SPI0 gated, its module clock off and PC0–PC4 not set to SPI (GCR 0x80, TCR 0x87, CCR 0x2); after the driver's reset GCR reads 0x83. *board*, release 202612131158.
- **The flash:** JEDEC ID 5E 40 18, ZBIT's 128 Mbit (16 MiB); SFDP 1.6 with one parameter header; status 0x00. Its first 16 KiB, read in 279 ms (about 58.6 KB/s at a 1 MHz clock), begin with an AArch32 branch and `eGON.BT0`: a boot image, whose not checked; SHA-256 `e76e8a68bb468cfde7e8daba08229e31fbce44c3e868616f4dd7acdf40f4e223`. *board*.
- The tree gives the flash 40 MHz; U-Boot is built with `CONFIG_SPI_FLASH_ZBIT` and `CONFIG_SPL_SPI_SUNXI`. *source*.
- `spi_nor`'s badge passes only the JEDEC ID, SFDP, status and read commands; that a write is refused is shown on the host only. *host*.
