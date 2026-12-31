# POCO C40 speaker investigation

2026-12-31 · frost, JR510, BOE bench · [100005-MOB-0103](../../issues/100005-MOB-0103-poco-audio.md)

## Silent on B156

The [B156 log](poco-c40-b156.md) collected during the trial (SHA-256
`b996485aca108a6de59813f57d60e72499a68953409ead27b21f60bd20481515`)
shows `[INIT] audio_gw NOT STARTED: NO DEVICE` at 0.661 s and TTS
`AUDIO=false` at 0.719 s. At b83e90220d the aarch64 audio_gw arm of
init/src/main.rs requires the H5 codec. Changing the volume does not
start a missing gateway. Web playback was tested separately in Chromium.

## OEM description

The [boot arguments and image hashes](poco-c40-usb-id.md#replaying-the-bootloader-selection-2026-12-26)
identify DTBO indices 6,14,17 for this bench. Use the
[offline check](../../tools/jr510_uboot/README.md#poco-c40-speaker-description)
with local Xiaomi V13.0.17.0.RGFRUXM images. The base tree alone is insufficient.
Board overlay 6 describes I²C4 (0x34503000), address 0x58, with a link
to a SIA8152. Overlay 16 describes an AW87xxx at the same address.
Never identify the chip by an ACK. The host checker replays the selection and makes no bus transaction.
An experimental loader with this diagnostic compiled on LEG9 but was
never flashed. The saved indices avoid changing the installed bootloader.
Physical identification and powered operation are pending.

The stock vendor volume's etc/mixer_paths.xml (SHA-256
`89af1a6792ff28a5e39f9a6e534fe8e746661ede1bf6cc01205fa1a7751a0de9`)
describes mono playback through RX_CDC_DMA_RX_1, RX4 / AIF2_PB, RX INT2_1
and AUX_RDAC. It contains controls for both amplifier families. The base
tree describes Bolero, WCD937x, APR audio services, a GLINK endpoint to
the ADSP, and a jlq,adsp-loader node. The audio system address is
0x340ea000. The loader node lists IRAM, DRAM, top RAM and DDR windows,
three clocks, two supplies and the names adsp.bin and adsp.lma.
These declarations do not establish the initialization sequence.

The ROM's dsp.bin is a FAT image. Its image directory holds adsp.bin,
adsp.lma and adsp.sig. See speaker_check.py for the exact sizes, hashes
and window limits. The comparison checks this ROM only and does not
authenticate a vendor signature or authorize loading. The reserved
adsp_mem_1 through adsp_mem_3 areas in jr510.c must remain reserved.
Keep the mailbox, firmware ownership, reset, power, DMA and rollback
contracts explicit before any hardware attempt. No firmware is distributed.

## Why no direct ELF copy

The first host check rejected a physical overlap. The owner's verified
`adsp.bin` is ELF32 little-endian machine 94 with entry 0x34000000.
`readelf -lW` and the host checker find 21 PT_LOAD headers. Zero-based
program header 25 maps 0x3400d800 to physical 0x9644d628 for 0x1fc00
bytes. Header 28 maps 0x34087000 to 0x96462310 for 0x22150 bytes.
Their physical intersection is [0x96462310, 0x9646d228). Blindly copying
both into DDR would overwrite part of one. The offline check reports
this as a blocker. The meaning of the stock load map and the order of
the transfers still need independent verification. No raw loader or
amplifier writes have been enabled.

## The companion map

On this ROM only, the separate 43008-byte adsp.lma has 105 populated
84-byte records and zero padding. A 64-byte name and five little-endian
32-bit fields (size, virtual address, physical destination, ELF file
offset and tag) match the ELF by section. All 105 SHF_ALLOC sections
match once, including four of zero length. Tag 5 matches the four
SHT_NOBITS sections (6533488 bytes). Tag 0 matches the SHT_PROGBITS
sections (11267620 bytes). With the companion destinations there is no
physical overlap. Some virtual addresses repeat. The check deliberately
uses the physical column for the overlap test. This is consistent with
a section-based transfer. How the OEM software starts and synchronizes
the DSP still requires evidence. The tool does no loading.

## LEG9 checks, 2026-12-31

The host selector built against the host libfdt from U-Boot v2026.10.
The six board IDs from the USB investigation were replayed with panel
and service overlay indices 14 and 17. Board index 16 selected AW87xxx.
Indices 4 to 8 selected SIA8152, including the recorded 6,14,17.
The base without overlays returned unknown. All six offline checks
matched the expected three DSP digests and the allocation totals above.
These are results for the saved descriptions and files only.
