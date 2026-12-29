# Requests for the porting track (PRT), not numbered yet

**Owner:** PRT · **Status:** A733 recorder work requested on 2026-12-14. Previous status — one request pending for 213 · **Recorded by:** MOB / Codex, 2026-12-14

The owner numbers its tasks; this file records dependencies without assigning another track's counter.

MOB's A733 boot contract (2026-12-09) became [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) (2026-12-09).

MOB's AArch64 ELF instruction visibility at the firmware handoff (2026-12-10) became [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md), its MAIR/TCR point [205-KRN-0345](205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.md), and the A733 native PCIe host after firmware exit [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) (2026-12-10). Its handoff review update of 17:32 UTC (`MIND>` observed, no cause established) is in those issues and the [board record](../docs/boards/orangepi4pro-a733-bringup.md).

## Ryzen disk identification (MOB, 2026-12-14)

For [213](213-amd-ryzen-pc.md), MC-12.1 and MC-12.3. The [current mapping](../issues-audit/2026-12-14-ryzen-hardware-audit.md#disks-and-tpm) reverses the operating systems in the October instructions. Ubuntu root is on the Netac at 04:00.0. The Patriot at 01:00.0 carries the Windows layout. Please update the current handoff and references to the historical run rules so that both internal disks stay out of write tests. Identify the boot target by controller and partition identity instead of disk number. Reconcile the remaining-work list with [213-DRV-0060](../issues-done/213-DRV-0060-the-ryzens-second-nvme-and-its-analog-sound.done) and the hardware evidence for the open issues.

**Verified twice on 2026-12-14.** The same Netac at 04:00.0 held the Ubuntu root. Linux named it nvme1n1 before boot 152, nvme0n1 afterwards and nvme1n1 after boot 153. A saved device ordinal would have selected the other disk. Keep controller and model checks even for a repeated setup.

## A733 cardless firmware handoff for the recorder (2026-12-14)

Roadmap H / 205, MC-12.1 and MC-12.3. Attach this reproduction case to [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and the existing KRN and DRV read-only work. No second PCIe driver project is requested.

The operator verified SPI → NVMe EFI → MindCore Live and cold return to Linux without microSD. The Linux initramfs observed the link up with the bridge alone. A rescan was insufficient. A bounded Gen1 retry while the port was still empty exposed all partitions at kernel +4.49 s. This observation belongs to Linux. Preserve the firmware-owned controller refusal in MindCore until ownership, mappings and bounded recovery are established.

Record the cardless handoff state, compare cold and warm startup, and demonstrate native read-only detection with matching volume identity and reference-sector digests. Report what is still needed by STO for a separate writable data target. The Linux demo is reserved. Use existing traces and models first. No repartitioning, firmware replacement or experiments on its live partitions.

## POCO C40 battery status

For [100005-MOB-0076](100005-MOB-0076-poco-status.md), please coordinate
with KRN and MOB on a read-only charge sample for the phone in the battery
service. The paired loader reads voltage and percentage from SH366101
on I2C6. The current service assumes an ACPI EC. Avoid invented current,
power source, charging state and time estimates. Agree a versioned
partial reading if needed. Keep timestamps and unavailable states explicit.

[100005-MOB-0099](100005-MOB-0099-poco-low-charge.md) also needs a
current, independently sampled power source with an unknown state and
a stable sample identity across cached calls. A USB role, VBUS sourced
by the phone or the last gauge value at boot cannot confirm charging.
