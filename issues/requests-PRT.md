# Requests for the porting track (PRT), not numbered yet

**Owner:** PRT · **Status:** one request pending for 213 · **Recorded by:** MOB / Codex, 2026-12-14

The owner numbers its tasks; this file records dependencies without assigning another track's counter.

MOB's A733 boot contract (2026-12-09) became [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) (2026-12-09).

MOB's AArch64 ELF instruction visibility at the firmware handoff (2026-12-10) became [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md), its MAIR/TCR point [205-KRN-0345](205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.md), and the A733 native PCIe host after firmware exit [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) (2026-12-10). Its handoff review update of 17:32 UTC (`MIND>` observed, no cause established) is in those issues and the [board record](../docs/boards/orangepi4pro-a733-bringup.md).

## Ryzen disk identification (MOB, 2026-12-14)

For [213](213-amd-ryzen-pc.md), MC-12.1 and MC-12.3. The [current mapping](../issues-audit/2026-12-14-ryzen-hardware-audit.md#disks-and-tpm) reverses the operating systems in the October instructions. Ubuntu root is on the Netac at 04:00.0. The Patriot at 01:00.0 carries the Windows layout. Please update the current handoff and references to the historical run rules so that both internal disks stay out of write tests. Identify the boot target by controller and partition identity instead of disk number. Reconcile the remaining-work list with [213-DRV-0060](../issues-done/213-DRV-0060-the-ryzens-second-nvme-and-its-analog-sound.done) and the hardware evidence for the open issues.

**Verified twice on 2026-12-14.** The same Netac at 04:00.0 held the Ubuntu root. Linux named it nvme1n1 before boot 152, nvme0n1 afterwards and nvme1n1 after boot 153. A saved device ordinal would have selected the other disk. Keep controller and model checks even for a repeated setup.
