# Orange Pi 4 Pro A733: bring-up state

**Date:** 2026-12-10 · **Tasks:** [205-MOB-0023](../../issues/205-MOB-0023-a733-boot-and-device-baseline.md), [205-PRT-0021](../../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-KRN-0340](../../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md) · **Constitution:** MC-12.1, MC-12.3, MC-12.9

This is a bring-up record, not a supported-platform profile or an observed
completed UEFI-to-kernel handoff contract. **The MIND loader reached HANDOVER;
execution of the kernel has not yet been observed.**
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
| Watchdog | `allwinner,wdt-v103` at 0x02050000 | U-Boot watchdog-only trial consumed its flag and returned to Ubuntu without its failure marker; native kernel feeding remains untested |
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
It was selected once by the opt-in boot script and ran the separate EFI
probe from NVMe. No SPI write was performed.

The probe at `056d11d00` completed on the board on 2026-12-10 and reset to
SD Ubuntu. The private journal is
`D:/OrangePi4/mind-port-20261209/efi-firstboot-20261210/probe-056d11d00-complete.log`,
SHA-256 `1f879fb60cbf19a624851d5068684a60aad7fcaf96113d81af546c8862a737b9`.
Its ELF/EFI execution is separate from MIND's loader and kernel.

| Observed EFI fact | Value |
| --- | --- |
| Probe SHA-256 | `231c637ba421bc4c1461a73dfcd2cc327f45ef7073807278a068f648a0c86376` |
| Entry level | EL1 |
| Installed private DT | 215204 bytes; SHA-256 `54f0995a558d072bb6c2f34de34e19ced25f4af40448820b8aa7feec7d04416b` |
| CPU descriptors | Eight, MPIDR 0x000 through 0x700; startup not tested |
| GOP | 1920x1080, stride 1920, BGR; two handles name the same framebuffer |
| Framebuffer | 0xfe000000, 8 MiB reserved by the firmware |
| DT reservations protected by EFI | 0x43000000..0x430a0000; 0x49340000..0x4a000000; 0xbbf10000..0xbc320000; BL31 0x48000000..0x49000000 |

Reserved allocations are rounded outward to the pinned EDK2's AArch64
64 KiB runtime granularity. Its first probe refused a 4 KiB-aligned base;
the older AAVMF used by QEMU accepted that base and did not reproduce the
board's refusal. The fixed probe passed valid-DT, invalid-DT and unmapped-
reservation QEMU runs (Effector `20261210115103.370772101_006629`) and then
the actual board trial. This map was captured before loading an OS; it is
not the final ExitBootServices map.

The [NVMe audit](../../issues-audit/2026-12-09-orangepi4pro-nvme-boot-prep.md)
records the actual SD-loader/NVMe-root Ubuntu boot and subsequent return to
SD. The disk holds a 512 MiB EFI partition, a 59.4 GiB Ubuntu root, and an
59.4 GiB MIND allocation. The first 98,566,144 bytes of the latter now contain
an experimental Live ISO with confirmed slots; the GPT and Ubuntu partition
were unchanged. Boot without a card and a permanent
dual-boot selector are not established by that experiment.

The H5/H618 image layout must not be used: its boot partition overlaps the
A733 vendor boot package beginning at byte 16793600. A future supported
catalog entry and writer must describe and check the complete A733 layout.

## MIND loader trial

The exact `cd18692b5` kernel with the existing `watchdog-test` feature was
packaged as a signed Live ISO, including a RAM-backed volume and confirmed
slots. This avoids requiring native A733 PCIe during the first kernel trial.
The nested-partition image passed QEMU through INIT STARTED (Effector
`20261210120855.756229176_006643`); its saved result records the configuration.

The board then persisted `MIND-REACHED 1 1 HANDOVER` and returned to SD Ubuntu.
This stage precedes ExitBootServices and does not establish kernel entry.
Image SHA-256 before the loader wrote its stage record:
`b0c09fab9ce369362b9aeef7d17e9c78ed47db532cdf1573fa06527c46a12d5b`.
Private EFI chain log SHA-256:
`3f368701e372dd1d0b7621d161ba29b2c58886b0823d4756e8921a929695540d`;
REACHED record SHA-256:
`7dccad462cffe61e74b3a424f984b35fdd75cc16b5b43d029c933448e71b846a`.

The pinned platform's `SunxiHdmiDxe/HdmiOnExitBootServices` explicitly disables
the display layer and blender. The MIND candidate builder now retains this
scanout, whose GOP memory remains reserved; this is a source-level finding,
not yet a successful hardware display result. An all-zero read of the old
framebuffer after Ubuntu restarted does not identify where MIND stopped.

## Next hardware evidence

PRT-0021 still requires a captured reset-to-U-Boot-to-UEFI trace and MIND's
loader and first kernel line with exact firmware/build IDs. The EFI probe
supplies the intermediate map, installed tree and entry level. KRN-0340 then
requires all eight CPUs and a peripheral interrupt on this configuration.
A working Linux desktop, parser tests and QEMU results do not replace those
checks. Storage, display, network and NPU support remain separately scoped;
none is inferred from the firmware candidate merely building.
