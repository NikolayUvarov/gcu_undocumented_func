# Marvell 88SE9123: a PCIe SATA controller that held up its disks

**Seen on:** `un-i7-930`, a gate machine (Core i7-930, an X58 board with the Intel ICH10's six SATA ports beside this controller), Ubuntu 26.04.1, Linux's `ahci` driver, 2026-12-31. PCI `1b4b:9123` rev 10, AHCI. MIND Core has not been run on it. No document of Marvell's was read.

| The system disk (WDC WD6402AAEX) and the data disk (ST2000DM001) on | What the kernel said |
|---|---|
| this controller | 47 requests of the system disk not answered in time in eight hours; at 15:44:24 local time `failed command: READ FPDMA QUEUED`, `hard resetting link` and I/O errors; SMART of both disks without a fault |
| the ICH10's ports (`8086:3a22`), the cables moved by the maintainer | 1 late request at the start and none more in the first hour of load, queue depth 32 on both |

- **What it does not show:** the thermal paste of the processor was replaced in the same stop, and the cables were seated anew. The controller, its cable or its slot may each be the cause. The disks are not, as they are the same.
- **What helped to tell it from a dying disk:** SMART had no pending, reallocated or uncorrectable sector, and no CRC error. A disk that is failing shows one of them.
- **For a gate machine:** the disks go to the chipset's own ports. `scripts/gater_diag.sh` prints each disk's controller, its late requests and its errors.
