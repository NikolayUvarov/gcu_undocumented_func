# Orange Pi 4 Pro A733: bring-up state

**Date:** 2026-12-10 · **Tasks:** [205-MOB-0023](../../issues/205-MOB-0023-a733-boot-and-device-baseline.md), [205-PRT-0021](../../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-KRN-0340](../../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md) · **Constitution:** MC-12.1, MC-12.3, MC-12.9

This is a bring-up record, not a supported-platform profile or an observed
UEFI-to-MIND handoff contract. **MIND has not booted on this board.**
The bench currently runs vendor Ubuntu 1.0.6, Linux 5.15.147-sun60iw2, from SD.

## Observed Linux baseline

The captured running device tree reports a 4 GiB RAM range starting at
0x40000000, with a 16 MiB BL31 reservation at 0x48000000 and additional
firmware/display reservations. All reserved ranges must be carried through
and excluded from allocation; the BL31 range alone is not the complete list.
It names eight PSCI CPUs with MPIDRs 0x000, 0x100, ..., 0x700 and SMC.
The reader from KRN-0340 decoded those records locally; this does not test
CPU startup in MIND or validate an eventual UEFI memory map.

| Resource | Captured vendor-tree description | MIND status |
| --- | --- | --- |
| GIC | GICv3, distributor 0x03400000, redistributor 0x03460000; no ITS found | Reader finds the records; physical interrupt handling untested |
| Console | UART0 at 0x02500000, `allwinner,uart-v100`, SPI 2 through wakeupgen; no explicit stdout-path | KRN-0340 adds stride 4 / width 4, explicit forwarding and serial0 fallback; physical output untested |
| Timer | Virtual timer PPI 11, directly under GIC | Reader finds interrupt ID 27; hardware tick untested |
| Watchdog | `allwinner,wdt-v103` at 0x02050000 | Distinct register offsets/key in KRN-0340; reset untested |
| PCIe / SSD | Linux discovers Realtek 10ec:5765 with the Gen1 overlay and bounded retry | Ubuntu NVMe-root boot tested; no native MIND A733 PCIe claim |
| NPU | Separate A733 NPU/DMA work | [178-MOB-0024](../../issues/178-MOB-0024-a733-npu-native-path.md), [178-KRN-0341](../../issues/178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md); no native MIND execution |

The physical UART settings used by vendor Ubuntu are 115200 8N1. The saved
vendor tree does not provide `current-speed` for this console; selecting it
does not establish that MIND has initialized its clocks, pins or baud rate.

## Debug connection

The manufacturer's manual, section 2.10.1 (printed page 35, PDF page 42),
shows the three-pin DEBUG header beside USB 2.0 and the end of the 40-pin
header. The photo labels GND, RXD and TXD. Use a USB-to-TTL adapter with
3.3 V logic: GND to GND, adapter RX to board TX, adapter TX to board RX.
Do not connect an adapter power wire; the board retains its own USB-C supply.
Confirm the labels and board orientation against the photo rather than
interpreting a left/right pin order without that orientation.

[Manufacturer's manual, mirrored PDF](https://device.report/m/91197f6046cb59a7032ee5fc45f08cafa9986e213bff7a8abf2d8be2492f23ce_optim.pdf#page=42).
The maintainer currently has HDMI only and no debug adapter connected.

## Prepared firmware and storage

The pinned [EDK2 candidate builder](../../tools/a733_firmware/README.md) is in
main. Its candidate uses RAM-only variables, excludes SPI FVB/FTW and the
upstream bitmap logo driver, and passed packaging/CRC/hash checks. The uImage
is staged on the board under `/home/un/mind-a733-firstboot/artifacts/`, with
manifest and source licences. Its SHA-256 is
`55f06cd38a285c7f7a9113c1e3563ce09f2565c39a6240ed63dd025775ae0f7f`.
It has not been selected by boot.scr or executed. No SPI write was performed.

The [NVMe audit](../../issues-audit/2026-12-09-orangepi4pro-nvme-boot-prep.md)
records the actual SD-loader/NVMe-root Ubuntu boot and subsequent return to
SD. The disk holds a 512 MiB EFI partition, a 59.4 GiB Ubuntu root, and an
unformatted 59.4 GiB MIND allocation. Boot without a card and a permanent
dual-boot selector are not established by that experiment.

The H5/H618 image layout must not be used: its boot partition overlaps the
A733 vendor boot package beginning at byte 16793600. A future supported
catalog entry and writer must describe and check the complete A733 layout.

## Next hardware evidence

PRT-0021 still requires a captured reset-to-U-Boot-to-UEFI trace, the actual
UEFI memory map and installed device tree, entry exception level, then MIND's
loader and first kernel line with exact firmware/build IDs. KRN-0340 then
requires all eight CPUs and a peripheral interrupt on this configuration.
A working Linux desktop, parser tests and QEMU results do not replace those
checks. Storage, display, network and NPU support remain separately scoped;
none is inferred from the firmware candidate merely building.
