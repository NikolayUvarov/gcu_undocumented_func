# Requests for the porting track (PRT), not numbered yet

**Owner:** PRT · **Status:** (2026-12-30: the POCO C40's battery status, MOB, became [100005-PRT-0026](100005-PRT-0026-a-battery-sample-with-its-unknowns.md)) A733 recorder work requested on 2026-12-14. The Ryzen's two disks named the right way round (MOB, 2026-12-14) is in [213](213-amd-ryzen-pc.md) (2027-01-01); the machine is retired. · **Recorded by:** MOB / Codex, 2026-12-14

The owner numbers its tasks; this file records dependencies without assigning another track's counter.

MOB's A733 boot contract (2026-12-09) became [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) (2026-12-09).

MOB's AArch64 ELF instruction visibility at the firmware handoff (2026-12-10) became [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md), its MAIR/TCR point [205-KRN-0345](../issues-done/205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.done), and the A733 native PCIe host after firmware exit [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) (2026-12-10). Its handoff review update of 17:32 UTC (`MIND>` observed, no cause established) is in those issues and the [board record](../docs/boards/orangepi4pro-a733-bringup.md).

## A733 cardless firmware handoff for the recorder (2026-12-14)

Roadmap H / 205, MC-12.1 and MC-12.3. Attach this reproduction case to [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and the existing KRN and DRV read-only work. No second PCIe driver project is requested.

The operator verified SPI → NVMe EFI → MindCore Live and cold return to Linux without microSD. The Linux initramfs observed the link up with the bridge alone. A rescan was insufficient. A bounded Gen1 retry while the port was still empty exposed all partitions at kernel +4.49 s. This observation belongs to Linux. Preserve the firmware-owned controller refusal in MindCore until ownership, mappings and bounded recovery are established.

Record the cardless handoff state, compare cold and warm startup, and demonstrate native read-only detection with matching volume identity and reference-sector digests. Report what is still needed by STO for a separate writable data target. The Linux demo is reserved. Use existing traces and models first. No repartitioning, firmware replacement or experiments on its live partitions.

## JR510 audio

MOB, 2026-12-31 · [100005-MOB-0103](100005-MOB-0103-poco-audio.md).
Please review the JR510 ADSP memory reservations and the board's handoff
of the DSP, codec and mailbox resources before allowing any mapping.
See [factory evidence](../docs/boards/poco-c40-audio.md).
