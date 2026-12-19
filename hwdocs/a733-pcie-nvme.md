# Allwinner A733 PCIe (sunxi-pcie-v300-rc) and the board's NVMe, as the firmware hands them over

**Scope:** the maintainer's Orange Pi 4 Pro, 2026-12-16 and trials 12–15 of 2026-12-12/13. MIND's firmware is the EDK2 candidate uImage `856589050d26`, chained from the SPI U-Boot, with `BOARD.DTB` `360316301b5a`. Linux is vendor 5.15.147-sun60iw2.

**Tasks:**
- [205-PRT-0023](../issues/205-PRT-0023-a733s-pcie-host-after-the-firmware.md), [205-KRN-0375](../issues/205-KRN-0375-the-a733s-pcie-configuration-reads.md), [205-KRN-0350](../issues/205-KRN-0350-the-a733s-nvme-started-read-only.md);
- the [bring-up record](../docs/boards/orangepi4pro-a733-bringup.md).

Evidence holds for this board and these builds (MC-12.1).

## The host, as the firmware leaves it

| Item | Value | Source |
|---|---|---|
| DBI | 0x06000000 + 0x480000; ID at +0 0xABCD1F6D | tree, trials 12 and 13 |
| Link status | DBI +0x400E0C, bits 1:0 = 3 when the link is up; read as 0x13 (trial 13) and 0x1F (the window) | MIND's reads |
| Outbound windows | region 0: CFG0 at 0x20000000 to bus 1; region 1: MEM 0x22000000–0x27FFFFFF, identity | KRN-0375's model |
| Endpoint | 01:00.0, ID 10EC:5765, class 010802 | MIND's reads |
| BAR0 | 0x22100000 (the firmware's; Linux assigns its own) | MIND's reads |
| PCI Command | 0x106 at the handover (memory decode and bus mastering on) | MIND's reads |
| In the loader's EFI_PCI_IO | the same SSD is `00:03.0` | 2026-12-16 board log |

## The NVMe at the handover

- **Before 2026-12-16:** the firmware left the controller enabled and ready. VS 0x10400, CAP.LO 0xFF0103FF (CAP.TO 0xFF, that is 127.5 s; MQES 1023), CC 0x460001, CSTS 0x1 (trials 12–15). The kernel refused it and kept the firmware's 40 boot-services ranges.
- **The firmware's admin queues:** ASQ 0x13C337000, ACQ 0x13C338000. Both lie in boot-services memory (memory-map type 3 or 4), above 4 GiB (2026-12-16).
- **Negative result.** A kernel-side clear of CC.EN was proposed and refused by KRN on 2026-12-16, for three reasons:
  - CAP.TO 0xFF allows 127.5 s;
  - it would put NVMe register work in the kernel;
  - it would skip the shutdown notification.
- **The stop that works** (205-PRT-0023, c79053271). MIND's aarch64 loader runs it after its last read of the disk and before ExitBootServices, through EFI_PCI_IO:
  1. CC.SHN = 01 (normal), until CSTS.SHST = 10;
  2. CC.EN and CC.SHN cleared, until CSTS.RDY = 0.

  Each wait is bounded by CAP.TO.
- **On the board:** `MIND CORE BOOT: NVME 00:03.0: SHUT DOWN (COMPLETE IN 26 MS) AND DISABLED IN 8 MS BEFORE THE HANDOVER: CC 0x0, CSTS 0x0` (ring log 2fe72a911763…).
  - After the disable this controller reads CC 0x0, not 0x460000: CC is cleared entirely. SHST does not survive the reset.
  - The kernel then found it idle (`CC 0x0 CSTS 0x0`), granted it, and took 72800 KiB of the firmware's boot-services memory back.
  - QEMU 8.2.2's NVMe model does the same at once (0 ms, CC 0x0).

## The SSD

| Item | Value | Source |
|---|---|---|
| Model / firmware | HYV128X3(XT) / VC400618; controller vendor 10EC | Linux sysfs, MIND Identify |
| Size | 250069680 sectors of 512 bytes (128035676160 bytes); one namespace; volatile write cache present | Linux, MIND |
| Layout | GPT: p1 EFI-SYSTEM (FAT32, sectors 2048–1050623); p2 Ubuntu root (ext4); p3 MIND's (an ISO9660 Live image at its start) | `sfdisk -d` |
| Sectors 0–2047 | SHA-256 ac4598289bc367b13882e4f1b69c502c8c5a3368fb47ef1f4e7940ee7a76b597, identical from Linux and from MIND's read-only `nvme` | 2026-12-16 |

## A FAT32 quirk that changes a raw comparison

Linux's vfat driver sets byte 0x41 of a mounted FAT32 volume's boot sector to 0x01 and clears it on a clean unmount.
- A raw read of the mounted EFI partition from Linux therefore differs in that byte from what MIND reads while the volume is unmounted.
- On 2026-12-16 the first MiB of p1 read from Linux, with byte 0x41 = 1, hashed to 9871d862…. MIND's read hashed to 04e9e30b….
- Linux's copy with that byte cleared hashes to 04e9e30b…, MIND's value exactly.

## Linux's side, for reference

Linux needs the Gen1 overlay and a bounded link retry to see the SSD ([NVMe audit](../issues-audit/2026-12-09-orangepi4pro-nvme-boot-prep.md)). Since 2026-12-14 the board boots without a microSD: the SPI U-Boot starts Ubuntu from NVMe p2.
