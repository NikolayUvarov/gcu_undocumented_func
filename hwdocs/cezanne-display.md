# The Ryzen's Radeon display engine (DCN 2.1): a survey for a display driver (213-DRV-0085)

A survey of the display engine of the Ryzen 9 5900HX's Radeon (Cezanne, `1002:1638` at 05:00.0) for 213-DRV-0086,
which is to light the HDMI monitor that stays dark under MIND Core. Read on 2026-11-20 and 2026-11-21 from Ubuntu's
Linux on the same machine (7.0.0-43-generic, with `amdgpu`), from MIND Core's boot log, and from Linux v7.0's source.
It is evidence for this machine and its two monitors only (MC-12.1), and its route is a plan, not a guarantee (MC-12.3).

## How it was read, and what went wrong

- **2026-11-20** (the owner session): connector names, the VBIOS image, Display Core's dump (`amdgpu_dm_dtn_log`).
- **2026-11-21, 13:27 UTC: a survey script hung the machine.** Run as root through the Effector agent, it read debugfs
  and sysfs files and then mapped BAR 5 (the register BAR) `PROT_READ` and read about 3675 display-engine registers
  in two passes, plus three SMU mailbox registers. The Linux agent stopped answering at 13:28:51; nothing came back,
  and a person had to power-cycle the Ryzen. **Which read did it cannot be told**: the script sent nothing out before
  its end and `/tmp` did not survive the cycle. The register read is the likely cause: Display Core's own dump reads the
  OTG, HUBP, DPP, MPCC, DSC and DIG blocks and never hung, while the script also read blocks Display Core does not read
  from that path (the PHYs' DPCS/RDPCS, DMCU, DMCUB, DCCG, GPIO, I2C, AUX, the VGA and interrupt blocks, the SMU
  mailbox), some of which may be clock- or power-gated. So "read-only" did not hold: **a register read of this device
  can hang the machine.** The rule since: no register read on the Ryzen under Linux by any route (BENCH.md, section 0).
- **2026-11-21, 14:58 UTC** (the owner session, after the power cycle): only files the kernel hands out, one step per
  operation, each sent out at once: `amdgpu_dm_dtn_log`, `amdgpu_firmware_info`, `amdgpu_dm_capabilities`, the DRM
  `state`, `framebuffer`, `clients`, the `amdgpu` lines of `dmesg`, `amdgpu_vbios` (55,296 bytes), `amdgpu_discovery`
  (the IP discovery table, 10,240 bytes), `amdgpu_pm_info`, the connectors' `status`, `modes` and `edid`, and
  `lspci -vv` of 05:00.0. Nothing hung. `amdgpu_dm_dmub_fw_state` was refused (`Operation not permitted`).
- Kept off the repository: the VBIOS image (the vendor's; SHA-256 `e04f13bed52078a3e04bd973e47c43d0186f3798182b9ebbe8ce82d6d08364c9`),
  the monitors' EDID bytes (they carry serial numbers), the raw dumps. They are in the owner session's scratch area.
- **Source read**: Linux **v7.0** (git.kernel.org, tag `v7.0`), the base of Ubuntu's 7.0.0-43, under
  `drivers/gpu/drm/amd/`; all of it carries AMD's MIT licence. The register headers are the same bytes as v6.12's.
  Files and the first 16 hex digits of their SHA-256:
  `include/renoir_ip_offset.h` 0be1f00100bfbb0e, `include/asic_reg/dcn/dcn_2_1_0_offset.h` 068e063f6801ccab,
  `include/asic_reg/dcn/dcn_2_1_0_sh_mask.h` 4d39f64a3d9f2ab2, `include/atomfirmware.h` be8817aba46ed37a,
  `include/discovery.h` bd64513b3397e3b2, `display/amdgpu_dm/amdgpu_dm.c` 8b7fc61f8a5b41da,
  `display/dc/resource/dcn21/dcn21_resource.c` 8c08c6b9a49439cb, `display/dc/bios/command_table2.c` 855c542d3cd96616,
  `display/dc/dce/dce_clock_source.c` 269443c43b28dfc3, `display/dc/optc/dcn10/dcn10_optc.c` 0555e7f3d0fbd75c,
  `display/dc/opp/dcn20/dcn20_opp.c` 4936196bc57d16b8, `display/dc/hwss/dcn20/dcn20_hwseq.c` 2d1840170cb199dc,
  `display/dc/hwss/dcn10/dcn10_hwseq.c` 28442e863dcfc390, `display/dc/hubbub/dcn21/dcn21_hubbub.c` e1af03a3e1c14d65,
  `display/dc/dio/dcn10/dcn10_link_encoder.c` f6d8f5109720c07d, `display/dc/dio/dcn10/dcn10_stream_encoder.c`
  3322bc2491c2e0e6, `display/dc/clk_mgr/dcn21/rn_clk_mgr_vbios_smu.c` fe95011e0942d513,
  `display/dc/gpio/dcn21/hw_translate_dcn21.c` a98d50bc5906a321, `amdgpu/gmc_v9_0.c` de41517fecd7e9ad,
  `amdgpu/mmhub_v1_0.c` 5fb631a7a26df618, `amdgpu/atom.c` 25614b1dc6724cd2. Nothing of it is copied here; the facts
  below are in this file's own words.

## The device

| | |
|---|---|
| Function | 05:00.0, `1002:1638` rev C4, subsystem `1002:0123`, class 030000 ("RENOIR" to `amdgpu`) |
| BAR 0 | memory, 64-bit, prefetchable, 256 MiB at 0xD0000000: the window onto the frame buffer carve-out |
| BAR 2 | memory, 64-bit, prefetchable, 2 MiB at 0xE0000000 (the doorbells) |
| BAR 4 | I/O, 256 bytes at 0xD000 |
| BAR 5 | memory, 32-bit, **not prefetchable, 512 KiB** at 0xFCB00000: the registers; MSI-X's table and PBA are in it at +0x42000 and +0x43000 |
| Command register | **0x0006 as the firmware leaves it** (memory and bus master on, I/O off): Linux logs `enabling device (0006 -> 0007)` when `amdgpu` takes it, and MIND Core's hardware report of 2026-11-19 read 0006 too. 0x0407 under `amdgpu`. |
| VBIOS | `113-CEZANNE-021`, fetched by Linux from the ACPI **VFCT** table; ATOM ROM header 2.2 at 0x188 |
| Display engine | DCN **2.1.0** (IP discovery: DMU, hw id 271), "Display Core v3.2.369 initialized on DCN 2.1" |
| Its register bases | discovery: **0x12, 0xC0, 0x34C0**, 0x9000, 0x2403C00 dwords: the segments `renoir_ip_offset.h` gives; a register's byte offset in BAR 5 is (segment base + offset) x 4 |
| SMU | MP1 v12.0.1, base 0x16000 dwords; SMC firmware 64.71.0 |
| Memory hub | MMHUB v1.5.0; GFX v9.3.0 |
| DMUB | firmware 0x0101002B, "Loading DMUB firmware via PSP", "DMUB hardware initialized" |
| The carve-out | "VRAM: 512M 0x000000F400000000 - 0x000000F41FFFFFFF", "RAM width 128bits DDR4"; GART 1024M at 0x0 |

**The carve-out's place in the GPU's address space** (0xF4_0000_0000) is not chosen by `amdgpu` on this APU: it reads it
from the memory hub's `MC_VM_FB_LOCATION_BASE/TOP` (`mmhub_v1_0_get_fb_location`), which the firmware set. On x86-64
APUs `amdgpu` reaches the carve-out at its system address rather than through BAR 0 (`gmc_v9_0_mc_init`); BAR 0
shows its first 256 MiB of 512 (to be confirmed: the inference is that BAR 0 starts at the carve-out's offset 0, where
the GOP's framebuffer is).

## The VBIOS's tables

Read with `scripts/hardware/amd_vbios_tables.py` (this repository), from the layouts of `atomfirmware.h`.

**Data tables** (index, name, format): 4 firmwareinfo 3.2, 6 lcd_info 2.1, 8 smu_info 3.1, 11 vram_usagebyfirmware
2.1 (**no reservation**: start 0, 0 KiB by firmware, 0 by driver), 12 gpio_pin_lut 2.1, 14 gfx_info 2.3,
15 powerplayinfo 9.1, 22 displayobjectinfo 1.4, 23 indirectioaccess 1.1 (5 bytes), 27 dce_info 4.3,
30 integratedsysteminfo **1.12**; and 3, 5, 7, 13, 17 that `atomfirmware.h` does not name.

**Command tables** (index, name, format, size): 0 asic_init 2.1 (460), **4 digxencodercontrol 1.5** (788),
**12 setpixelclock 1.7** (1052), **13 enabledisppowergating 2.1** (1230), 34 blankcrtc 1.1, 35 enablecrtc 1.1,
41 getsmuclockinfo 3.1, 42 selectcrtc_source 2.3, 46 setdceclock 2.2, 49 setcrtc_usingdtdtiming 1.1,
50 externalencodercontrol 2.3 (10 bytes: empty), 54 processi2cchanneltransaction 1.1, 60 computegpuclockparam 1.8,
**76 dig1transmittercontrol 1.6** (268), 78 processauxchanneltransaction 1.2; and the unnamed internal 6, 9, 19, 20,
21, 23, 33, 37, 39, 43, 44, 45, 51, 53, 56, 61, 75, 77 (4289 bytes, the largest: by its size likely what the transmitter
table calls for the PHY; not disassembled), 79. The revisions of 4, 12, 13 and 76 are those Display Core's
`command_table2.c` drives on DCN 2.1.

**The display paths** (displayobjectinfo 1.4, six paths; the records follow each):

| Path | Connector | Encoder, PHY | DDC (I2C record) | HPD (record) | Linux's name |
|---|---|---|---|---|---|
| 0 | `330C` HDMI type A, enum 3 | `211E` UNIPHY enum 1: **PHY A** | id 0x90: line 0, HW engine, `DC_GPIO_DDC1` | pin 1: `DC_GPIO_HPD_A` bit 0, HPD 1 | **HDMI-A-1** |
| 1 | `340C` HDMI type A, enum 4 | `221E` UNIPHY enum 2: PHY B | 0x91: line 1, `DC_GPIO_DDC2` | pin 2: bit 8, HPD 2 | HDMI-A-2 |
| 2 | none | `2120` UNIPHY1 enum 1: PHY C | 0x90 | pin 0 | (no connector) |
| 3 | `3113` DisplayPort, enum 1 | `2220` UNIPHY1 enum 2: PHY D | 0x92: line 2, `DC_GPIO_DDC3` | pin 3: bit 16, HPD 3 | DP-1 |
| 4 | `3213` DisplayPort, enum 2 | `2121` UNIPHY2 enum 1: **PHY E** | 0x93: line 3, `DC_GPIO_DDC4` | pin 4: bit 24, HPD 4 | **DP-2** |
| 5 | `7103` (a generic object) | none | its records are the look-up tables: HPD pins 1-5, AUX/DDC ids 0x90-0x94 | | |

- Encoder caps 0x0F on the HDMI paths and 0x10F on the DP ones (bit 8: a USB-C type connector).
- The GPIO table gives each pin's register: HPD pins 1-5 are bits 0, 8, 16, 24, 26 of `DC_GPIO_HPD_A` (dword 0x5DB5,
  BAR byte 0x176D4); DDC lines 0-4 are `DC_GPIO_DDC1_A` to `DC_GPIO_DDC5_A` (dwords 0x5D91 to 0x5DA1, step 4), bit 8.
  `hw_translate_dcn21.c` maps HPD_A's bits to HPD 1-6 and DDC1-5 to the I2C engine's lines.
- The integrated system information 1.12 lists the board's real outputs (`extdispconninfo` 1.1): paths 0, 1, 3 and 4,
  each with AUX/DDC and HPD look-up index equal to its order (0-3), channel mapping 0xE4 (lanes not swapped), no
  inversion, no external encoder or retimer, DP caps 0x0100. The DVI/HDMI tuning sets (TMDS, hdmiCLK5, hdmiCLK8) are
  all zero, the spread spectrum figures too.
- **Which connector is which**: `amdgpu_dm` makes one connector per link in link order, and Display Core makes the
  links from the paths that have a connector (0, 1, 3, 4). The DRM state lists HDMI-A-1, HDMI-A-2, DP-1, DP-2 in that
  order; `HDMI-A-1` is on `crtc-0`, `DP-2` on `crtc-1`; Display Core's dump shows "DP link training complete" on link 3
  only. So **HDMI-A-1 is path 0 (PHY A, DDC line 0, HPD 1)** and **DP-2 is path 4 (PHY E)**. Confidence: high (three
  agreeing observations; no register of the DIG back ends read).

## The monitors and their modes

| | HDMI-A-1 (dark under MIND Core) | DP-2 (the firmware's) |
|---|---|---|
| EDID | `TRG` product 0x3418, 2023, EDID 1.3, "KQ34C144C", 81 x 35 cm | `GSM` product 0x7717, 2022, EDID 1.4, "16MQ70", 34 x 22 cm, 10 bits a colour |
| Range limits | 48-101 Hz, 60-222 kHz, 680 MHz | 56-75 Hz, 30-130 kHz, 340 MHz |
| CTA extension | VICs 1-5, **16** (1080p60), 17-20, 31, 63, 93-97; HDMI 1.4 block (address 2.0.0.0, deep colour 30/36/48, 680 MHz) and HDMI Forum block (680 MHz): an HDMI 2.0 sink | VICs 16, 4, 3, 1, 31, 19, 18, 5, 20; no HDMI block |
| Preferred timing | **3440x1440 at 60 Hz, 324 MHz**: h 3440 + 48 + 32 + 80 = 3600, v 1440 + 3 + 5 + 52 = 1500, hsync +, vsync - | **2560x1600 at 59.97 Hz, 268.5 MHz**: h 2560 + 48 + 32 + 80 = 2720, v 1600 + 3 + 10 + 33 = 1646, hsync +, vsync - |
| Other detailed timings | 2560x1440 at 59.95 Hz (241.5 MHz), 3440x1440 at 100 Hz (540 MHz), 2560x1440 at 119.8 Hz (497 MHz) | 2560x1600 at 75 Hz (338 MHz), 2560x1440 at 59.95 Hz (241.5 MHz), 2560x1600 at 30 Hz (132.25 MHz) |
| Mode in use under Linux | the preferred one (`crtc-0`: 324000, 3440 3488 3520 3600, 1440 1443 1448 1500, +h -v) | the preferred one (`crtc-1`: 268500, 2560 2608 2640 2720, 1600 1603 1613 1646) |

The HDMI monitor's 324 MHz is below 340 MHz, so its preferred mode needs no HDMI 2.0 scrambling at 8 bits a colour, but
it is above one DVI link's 165 MHz: DVI signalling carries 1080p60 (148.5 MHz) and not 3440x1440.

## Linux's state with both monitors lit

From Display Core's dump (`amdgpu_dm_dtn_log`, 2026-11-21; identical in its OTG rows to 2026-11-20's):

- **Pipes.** All four HUBP/DPP pipes are in use, two per monitor by MPC combining: MPCC 0 (DPP 0) over MPCC 3 (DPP 3)
  into OPP 0 for the HDMI monitor (HUBP 0 and 3, 1720x1440 each); MPCC 1 (DPP 1) over MPCC 2 into OPP 1 for DP (HUBP 1
  and 2, 1280x1600 each). Every HUBP: format 8h, swizzle 19h (tiled), DCC on, not blanked; addr_hi **0**. DPP colour
  paths bypassed. DSC off on its three instances. No stream encoder carries DSC or secondary streams.
- **Timing generators** (as the dump prints them):

  | OTG | h_total | h_blank start/end | h_sync end, pol | v_total | v_blank start/end | v_sync end, pol | drives |
  |---|---|---|---|---|---|---|---|
  | 0 | 3599 | 3552 / 112 | 32, 0 (+) | 1499 | 1497 / 57 | 5, 1 (-) | HDMI-A-1 |
  | 1 | 2719 | 2672 / 112 | 32, 0 (+) | 1645 | 1643 / 43 | 10, 1 (-) | DP-2 |

  These are exactly the EDIDs' preferred timings in the OTG's convention (sync from 0, blank end after the back porch,
  totals minus one): `tests/display_host.rs` checks the arithmetic both ways.
- **Clocks** as Display Core calculated them: DISPCLK 328.876 MHz, DPPCLK 162.809 MHz, DCFCLK 400 MHz (deep sleep
  20.25 MHz), FCLK 400 MHz, SOCCLK 400 MHz.
- **Watermarks**: set 0 urgent 16.312 us, self-refresh enter/exit 84.333/19.895 us, DRAM clock change 28.020 us.
- **The framebuffers**: ARGB/ABGR 8888 with an AMD DCC modifier (0x200000440517901), 21,495,808 bytes for 3440x1440
  (pitch 13,824) and 17,301,504 for 2560x1600 (pitch 10,240), double-buffered; a 256x256 cursor; fbcon's linear
  3440x1600 XR24 buffer with pitch 13,824 (3456 pixels: a linear pitch rounded up to 64 pixels).
- **Where Linux scans out from**: HUBP's high address is 0 on all four pipes, so the surfaces are below 4 GiB in the
  GPU's address space, inside the GART (0 to 1 GiB), not in the carve-out (0xF4_xxxx_xxxx): **Linux scans out of system
  RAM through the GART's page tables.** That is not a model for MIND Core's first framebuffer, which needs no GPU page
  tables if it lies in the carve-out (below).

## What the firmware leaves for MIND Core

Known now:
- One output, `DP-2`, at 2560x1600, framebuffer at 0xD0000000 (BAR 0's base), stride 2560 pixels, BGR (the loader's
  lines on every boot, release 202611211156: `GOP 0: 2560x1600 STRIDE 2560 BGR FB 0x00000000D0000000 CONSOLE`). By the
  paths above, that is **PHY E** with DIG back end E.
- The command register 0x0006; BAR 5 512 KiB; MIND Core's kernel leaves display functions' bus mastering on
  (`kernel/src/pci.rs`, `stop_mastering`).
- The carve-out's GPU address, which the firmware set and Linux only read: 0xF4_0000_0000, 512 MiB.

Not known, and needed by the route: which OTG, OPP, HUBP and DIG front end the GOP uses for DP-2 (Linux's assignment
says nothing of the firmware's), its HUBP surface address, `DCN_VM_FB_LOCATION_*`, the pixel clock source it chose
(PHY E's PLL), DISPCLK, which pipes are powered, the HDMI connector's HPD sense under MIND Core, and whether the GOP
left the DMCUB running. **Two ways to close it:**

Closed by way 1 (213-DRV-0086 step 1: runs 1 to 7, then batch 8 for the DMCUB, 2026-11-21).
- **The pipe:** OTG0 from OPP0, DIG front end E into PHY E's back end (DP, `DIG_MODE` 0, HPD 4), HUBP0 at
  0xF4_0000_0000.
- **Clocks:** the pixel clock from OTG0's DP DTO, not a PHY PLL; DISPCLK and DPPCLK at divider id 0x14, settled.
- **Power:** all four pipes' HUBP and DPP powered, HUBP1 to HUBP3 blanked on their own idle OTGs.
- **Aperture:** `DCN_VM_FB_LOCATION` 0xF4_0000_0000 to 0xF4_1FFF_FFFF, `DCN_VM_FB_OFFSET` 0x8_1000_0000.
- **HPD:** sensed on HPD 1 (HDMI-A-1) and HPD 4 (DP-2).
- **The DMCUB:** on the board and held in reset, never started: `DMCUB_CNTL` 00020000 (`DMCUB_ENABLE` 0,
  `DMCUB_SOFT_RESET` 1), its timer still, its scratch registers, mailboxes and GPINT registers 0 (batch 8, 20:38 UTC).

The issue has each value.

1. **A read under MIND Core**, by `display` with KRN's grant of BAR 5 (213-DRV-0086 step 1), in the batches proposed
   below, each sent to the log before the next. Preferred: it is the very state MIND Core inherits.
2. **Linux started once without `amdgpu`** (for example `modprobe.blacklist=amdgpu`), so that the GOP's state stays,
   and the same batches read there. Not done: it changes the boot parameters, and register reads under Linux are now
   forbidden on this bench.

## The DMUB question

**Answer: a TMDS mode set on DCN 2.1 does not need the DMUB, by Linux's source; it needs the VBIOS command tables,
which the host can run itself. Shown on this machine since** (below). The evidence:

1. Display Core uses the DMUB on DCN 2.1 for: ABM and PSR (`dmub_abm`, `dmub_psr`: eDP panels; this machine has none),
   the hardware lock manager (for PSR and replay links), and four VBIOS command tables when
   `debug.dmub_command_table` is set: encoder control, transmitter control, set pixel clock and display power gating
   (`command_table2.c`: each `if (dmub_srv && dmub_command_table)` sends a DMUB command, else runs the table through
   `amdgpu_atom_execute_table`, the host's ATOM interpreter).
2. `dmub_command_table` is the default on DCN 2.1 (`dcn21_resource.c`, `debug_defaults_drv`), and is turned off when
   Display Core uses the older DMCU instead: `if (!dc->config.disable_dmcu) { ...dcn21_dmcu_create...;
   dc->debug.dmub_command_table = false; }`.
3. `amdgpu_dm.c` sets `disable_dmcu = false` on DCN 2.1 for DMUB firmware versions 0, 0x1 and 0x01000000 (early
   linux-firmware releases), and true for any later one. So Linux itself ran DCN 2.1 with the four tables executed by
   the host's interpreter; with today's 0x0101002B they go to the DMUB.
4. Nothing else in the TMDS path (OTG, OPP, DIG, DCCG writes) goes through the DMUB.

So the route runs the command tables on the CPU, as Linux did with early firmware, and leaves the DMUB alone. Its
firmware (`amdgpu/green_sardine_dmcub.bin`, loaded through the PSP) would only be needed for PSR/ABM, which no monitor
here uses. Linux also requires the DMUB file to load its display driver at all (`AMDGPU_UCODE_REQUIRED`); that is
Linux's choice, not the hardware's.

**Shown on this machine since** (the two things this section named as missing on 2026-11-21; that machine, its
firmware and its two monitors, MC-12.1):
- **The DMCUB as the firmware leaves it:** held in reset, never started (213-DRV-0086, step 1's batch 8).
- **The route's step 3:** first light on 2026-11-22 (boot 66, 213-DRV-0086), tables 12, 4 and 76 run to their end by
  `display`'s own interpreter with the DMCUB left in reset; HDMI-A-1 showed the engine's squares, then MIND Core's
  picture and the mirror (213-DRV-0092, boot 76) and the monitor's own mode (213-DRV-0095, boot 81).

What running the tables on the CPU takes: an ATOM bytecode interpreter in `display` (Linux's `amdgpu/atom.c`, MIT, is
some 1500 lines: opcodes for register, parameter, workspace, data-table and I/O accesses, jumps, calls to other
tables, delays), the VBIOS image (from the ACPI VFCT table, as Linux takes it), and a guard: the tables write registers
anywhere in BAR 5 (and, through `indirectioaccess`, indirectly), so every access is checked against the engine's
window (DCN bytes 0x48 to 0x1B000, the SMU mailbox) and logged. Before any table runs on the machine, the same
interpreter can run each table on LEG9 against a register model with the image, to list exactly what it writes for
first light's parameters: that answers "what the tables write" without hardware.

## A route to first light on HDMI-A-1

The smallest the evidence supports. Each step names its source here; none has run (MC-12.3). `display/src/dcn.rs`
holds steps 4 to 10 as an ordered plan, checked against a model by `tests/display_host.rs`.

0. **Read first** (213-DRV-0086 step 1, the batches below): the firmware's OTG/OPP/DIG front end for DP-2, the powered
   pipes, DISPCLK, `DCN_VM_FB_LOCATION_*`, HPD 1's sense. Everything after leaves those instances alone and is checked
   against them after each step ("What the firmware leaves").
1. **The output**: path 0, connector HDMI type A (object id byte 0x0C), encoder UNIPHY (0x1E) on **PHY A**, DIG back
   end A, HPD 1 (HPD block 0, `DC_HPD_INT_STATUS.DC_HPD_SENSE`), DDC on I2C line 0 (`DC_GPIO_DDC1`) ("The display
   paths").
2. **The monitor**: its EDID over DDC (later; Linux's copy gives it now), parsed by `display/src/edid.rs`.
3. **The mode**: CTA 1080p60 (VIC 16, which the monitor lists), 148.5 MHz, in **DVI signalling** (DIG mode 2, every
   HDMI sink takes it; no infoframes): within one TMDS link and far below the DISPCLK the firmware runs for 2560x1600
   ("The monitors", "Clocks"). The monitor's own 3440x1440 at 324 MHz comes after, in HDMI mode without scrambling, and
   may need a higher DISPCLK (an SMU message, `VBIOSSMC_MSG_SetDispclkFreq` = 4 through `MP1_SMN_C2PMSG_67/83/91`,
   `rn_clk_mgr_vbios_smu.c`).
4. **The pipe**: the lowest timing generator the firmware leaves off (by Linux's numbering likely OTG 1 if the GOP took
   OTG 0), its OPP of the same number, DIG front end A. No HUBP, DPP or MPC: their power domains stay as they are.
5. **The OTG's clocks**: `ODMn_OPTC_INPUT_CLOCK_CONTROL` (CLK_EN, GATE_DIS; wait CLK_ON), `OTGn_OTG_CLOCK_CONTROL`
   (likewise) (`optc1_enable_optc_clock`). Plain register writes.
6. **The pixel clock**: VBIOS table **12 setpixelclock 1.7**: 1,485,000 x 100 Hz, PLL `ATOM_COMBOPHY_PLL0` (20, PHY A's
   PLL), encoder 0x1E, mode DVI, CRTC n; then `PHYPLLA_PIXCLK_RESYNC_CNTL.PHYPLLA_DCCG_DEEP_COLOR_CNTL` = 0 (8 bits)
   (`dce112_program_pix_clk`). The table chooses the OTG's pixel rate source (`OTGn_PIXEL_RATE_CNTL`,
   `OTGn_PHYPLL_PIXEL_RATE_CNTL`); TMDS needs no DP DTO.
7. **The timing**: `OTGn_OTG_H_TOTAL` 2199, `H_SYNC_A` 0/44, `H_BLANK_START_END` 2112/192, `V_TOTAL` (and `_MIN`, `_MAX`)
   1124, `V_SYNC_A` 0/5, `V_BLANK_START_END` 1121/41, both polarities positive, no interlace, `VTGn_CONTROL`
   `VCOUNT_INIT` 1121, global sync (`VSTARTUP_PARAM` inside the blank), RGB (`OPTC_DATA_FORMAT` 0), no divide-by-two
   (`optc1_program_timing`). Plain register writes; the arithmetic is `display/src/timing.rs`.
8. **The test pattern**: `OPP_PIPEn_OPP_PIPE_CONTROL.OPP_PIPE_CLOCK_EN`, then the OPP's **display pattern generator**:
   `DPGn_DPG_DIMENSIONS` 1920x1080, `DPG_OFFSET_SEGMENT` 0, `DPG_CONTROL` = EN, mode 0 (RGB colour squares), VESA
   range, 8 bits, VRES/HRES 6 (`opp2_set_disp_pattern_generator`). DCN 2.1's OTG has no pattern of its own (no
   `OTG_TEST_PATTERN_*` register in `dcn_2_1_0_offset.h`); the DPG needs no framebuffer.
9. **Start**: `ODMn_OPTC_DATA_SOURCE_SELECT.OPTC_SEG0_SRC_SEL` = OPP n, `VTGn_CONTROL.VTG0_ENABLE`, `OTGn_OTG_CONTROL`
   `DISABLE_POINT_CNTL` 3 and `MASTER_EN` (`optc2_enable_crtc`); wait for `OTG_CURRENT_MASTER_EN_STATE` and two moves
   of `OTG_STATUS_FRAME_COUNT`.
10. **The encoder and the PHY**: VBIOS table **4 digxencodercontrol 1.5**, stream setup (0x0F) for DIG A, DVI, 4 lanes,
    14,850 x 10 kHz, 8 bits; `DIG0_DIG_FE_CNTL.DIG_SOURCE_SELECT` = OTG n, RGB 8 bits; `DIG0_DIG_BE_CNTL` mode 2 (DVI)
    and front end A; VBIOS table **76 dig1transmittercontrol 1.6**, action ENABLE for PHY A: DVI, 4 lanes, symbol clock
    14,850 x 10 kHz, HPD 1, front end A, connector 0x0C (`dcn10_link_encoder_enable_tmds_output`); then a `DIG_START`
    pulse.
11. **Seen**: the maintainer sees colour squares on the HDMI monitor while the DP monitor keeps MIND Core's screen;
    the firmware's registers read the same after as before.

What goes where: **VBIOS command tables** for the pixel clock (12), the DIG stream setup (4) and the PHY (76), run by
an interpreter on the CPU; **plain register writes** for the OTG, OPTC, VTG, OPP, DPG, DIG front and back end wiring
and the deep colour resync; **SMU messages** only for a higher DISPCLK later; **DMUB** not at all. Not done by the
route: Display Core's "golden init" (`dcn10_bios_golden_init`: table 13 for the whole engine and each pipe), which would
turn the firmware's pipe off too.

## The register map used

- Segments 0x12, 0xC0, 0x34C0 dwords (DCN_BASE; confirmed by the IP discovery table). DCCG's registers are in segment
  1, the rest of the engine in segment 2; the engine spans BAR 5 bytes 0x48 to about 0x1B000, the SMU mailbox is at
  0x58A0C/0x58A4C/0x58A6C.
- Instance strides (dwords): OTG 0x80 (OTG0_OTG_H_TOTAL 0x1B2A), ODM/OPTC 0x10 (0x1ACA), VTG 1 (0x528), OPP_PIPE and
  DPG 0x5A (0x188C, 0x1854), DIG and DP 0x100 (DIG0_DIG_FE_CNTL 0x2068, DIG0_DIG_BE_CNTL 0x20AF), HPD 8 (0x1F14),
  HUBP 0xDC (0x5E5), DPP 0x16B (0xCC5), MPCC 0x1B (0x1271), DCCG's OTGn_PIXEL_RATE_CNTL 4 (0x80); PHYPLLA-D
  resync 0x40-0x43 and PHYPLLE 0x4C.
- Fields as `dcn_2_1_0_sh_mask.h` gives them; those used are named in `display/src/dcn.rs`.

## Registers the route needs that Display Core's dump does not give, and a read proposed as safe

Proposed for 213-DRV-0086 step 1 **under MIND Core, with KRN's grant of BAR 5, and only on the owner session's word**:
one block a batch, each batch's values written to the log before the next starts, so that a hang names its batch.
"Read by Display Core" means Linux's own driver reads it in normal running on this machine, which did not hang.

| Batch | Registers (instance 0's dword; all instances) | Why it is safe to read |
|---|---|---|
| 1. HPD | `HPDn_DC_HPD_INT_STATUS` (0x1F14 + 8n), `HPDn_DC_HPD_CONTROL` (0x1F16 + 8n), n = 0-4 | Display Core reads the HPD sense on every detection; the HPD block is always on |
| 2. OTG state | for n = 0-3, what `optc1_read_otg_state` reads: `OTG_CONTROL`, `OTG_H_TOTAL`, `OTG_H_BLANK_START_END`, `OTG_H_SYNC_A`, `OTG_H_SYNC_A_CNTL`, `OTG_V_TOTAL`, `OTG_V_TOTAL_MIN/MAX/CONTROL`, `OTG_V_BLANK_START_END`, `OTG_V_SYNC_A`, `OTG_V_SYNC_A_CNTL`, `OTG_VERTICAL_INTERRUPT1/2_CONTROL/POSITION`, `ODMn_OPTC_INPUT_GLOBAL_CONTROL`; plus `OTG_CLOCK_CONTROL` (0x1B86) and `ODMn_OPTC_DATA_SOURCE_SELECT` (0x1ACB) | Display Core's dump reads these for all four OTGs, enabled or not, and did three times on this machine without harm |
| 3. Power | `DOMAINn_PG_STATUS`, n = 0-7 (segment 2, 0x81 + 2n) | Display Core polls them whenever it gates or ungates a pipe (`hubp_pg_control`, `dpp_pg_control`) |
| 4. HUBP | for each pipe whose domain batch 3 shows powered only: `HUBPREQn_DCSURF_PRIMARY_SURFACE_ADDRESS` and `_HIGH`, `HUBPn_DCSURF_SURFACE_CONFIG`, `HUBPREQn_DCSURF_SURFACE_PITCH`, `HUBPn_DCHUBP_CNTL` | the dump reads every HUBP, but under Linux all four were powered; a gated one is not read |
| 5. DIG | `DIGn_DIG_FE_CNTL` (0x2068 + 0x100n), n = 0-4; `DIGn_DIG_BE_CNTL` and `DIGn_DIG_BE_EN_CNTL` (0x20AF/0x20B0 + 0x100n) for n = 0, 1, 3, 4 (the board's PHYs A, B, D, E) | Display Core reads every link's back end at start (`is_dig_enabled`, `get_dig_frontend`) and every front end in its dump |
| 6. Address space | `DCN_VM_FB_LOCATION_BASE`, `_TOP`, `DCN_VM_FB_OFFSET`, `DCN_VM_AGP_BOT/TOP/BASE` (segment 2, 0x493-0x498) | the DCHUBBUB's own registers, which Display Core writes at start; its domain is never gated while a pipe runs |
| 7. Clocks | `OTGn_PIXEL_RATE_CNTL`, `OTGn_PHYPLL_PIXEL_RATE_CNTL` (segment 1, 0x80/0x83 + 4n), `PHYPLLx_PIXCLK_RESYNC_CNTL` (0x40-0x43, 0x4C), `DENTIST_DISPCLK_CNTL` (0x64) | DCCG is the clock controller the others are gated by; Display Core writes and reads these in every mode set. The weakest argument here: read last |

**Left out, by the owner session's word and by their risk**: the PHYs' DPCS/RDPCS, DMCU and DMCUB, DSC, every mailbox
(SMU, DMUB inbox/outbox), AUX and I2C data, VGA, audio, interrupt and performance-counter blocks. Values the route
needs from those (the PHY's state, the PLLs' lock) come from the VBIOS tables' own waits, not from reads of ours.

## The memory a second framebuffer needs (for KRN)

- **The carve-out through BAR 0**, after the GOP's framebuffer: the engine scans the carve-out through its own system
  aperture (`DCN_VM_FB_LOCATION_BASE/TOP`, in 16 MiB units, filled by `hubbub21_init_dchub` from the memory hub's
  values), with **no GPU page table, no GART, no IOMMU mapping and no PCI bus mastering of host memory**. A buffer at
  BAR 0 offset X is scanned out at GPU address `FB_LOCATION_BASE + X` (0xF4_0000_0000 + X if batch 6 confirms the
  firmware's base and that BAR 0 starts at the carve-out's offset 0).
- Room: the GOP's framebuffer uses BAR 0 [0, 0xFA0000). 3440x1440 linear at 4 bytes with the pitch rounded to 3456
  pixels (13,824 bytes, as Linux's fbcon did) is 19,906,560 bytes; at offset 0x1000000 (16 MiB) it ends below
  0x2300000, inside BAR 0's 256 MiB. The VBIOS reserves nothing (vram_usagebyfirmware is empty); Linux put its PSP TMR
  and page tables at the carve-out's top, beyond BAR 0.
- System RAM instead would need the GART (VM context 0's page table, which `amdgpu` keeps in the carve-out) or the AGP
  window set up in the memory hub that the graphics engine shares: the reason to prefer the carve-out.
- Confidence: medium. The facts are from Linux's source and boot lines and the GOP's own framebuffer at BAR 0's base;
  the firmware's `DCN_VM_FB_LOCATION_*` (0xF4_0000_0000, 512 MiB) and its HUBP address (0xF4_0000_0000, BAR 0's offset 0)
  were read under MIND Core since (213-DRV-0086 step 1, batches 6 and 4) and agree.
- **The frame pool keeps out of it:** MIND Core's hardware report (hw0054, release 202611211819) lists the firmware's
  memory map ending with a reserved region 0x8_0E30_0000 to 0x8_2FFF_FFFF (541 MiB) below `TOP_MEM2` 0x8_3000_0000,
  room for the 512 MiB carve-out from 0x8_1000_0000; the frame pool (31,982 MiB) takes only conventional memory.
  Its exact start, batch 6's `DCN_VM_FB_OFFSET`, reads 0x810: system address 0x8_1000_0000 (213-DRV-0086, run 7).

## What first light's VBIOS tables write (213-DRV-0086, on LEG9 against a model)

`display/src/atom.rs` interprets ATOM command tables (the bytecode as Linux v7.0's `amdgpu/atom.c` describes it; the
code is this project's). `tests/display_atom_host.rs` runs tables 12, 4 and 76 of the Ryzen's image (given by
`MIND_AMD_VBIOS`; the case says it skips without it) with the parameters `dcn::first_light` builds for 1080p60 in DVI on
PHY A through OTG 1 and DIG front end A, against registers kept as memory. Nothing ran on the machine. Sources added to the list above (Linux v7.0, first 16 hex digits of SHA-256): `amdgpu/atom.h` 6157ba431d5fd2ce, `include/asic_reg/dpcs/dpcs_2_1_0_offset.h` b3d7d93daa72e809, `include/asic_reg/dpcs/dpcs_2_1_0_sh_mask.h` 50c813a5c9290309.

**The interpreter's bounds.** Before a table runs: its index within the master command table, its entry non-empty, its
header and length within the image. While it runs: every opcode and operand fetched from inside that table, every jump
and SWITCH target inside it, every data read (`ID`) inside the image, the work space within the table's own size, the
parameter space within 64 dwords, the scratch within 20 KiB; a register only in direct (MM) mode and only through
`Reg::new` (the engine's bytes and the SMU mailbox, never the MSI-X bytes), with the register block added before the
check; no PCI, system or indirect I/O and no PLL or MC argument; unknown opcodes, REPEAT, SAVEREG and RESTOREREG
refused; at most 1,000,000 instructions, 8 nested calls and 5 s of delays a run. Where Linux carries on silently (an
unknown opcode ends the table, an index out of range reads 0xCDCDCDCD), this one stops with an error naming the table
and the offset. 11 host cases cover the opcodes on synthetic images and each bound.

**Four statuses the model answers for the hardware** (assumptions, each where a table waits on it):

| Register (PHY A) | Bit | Awaited | Bound in the table |
|---|---|---|---|
| `RDPCSTX0_RDPCSTX_PHY_CNTL0` | 28 `RDPCS_SRAM_INIT_DONE` | set (table 77 at 0xB864) | **none** |
| `RDPCSTX0_RDPCSTX_PHY_CNTL3` | 5, 13, 21, 29 `TX_ACK` of each lane | equal to the lane's `TX_REQ` (0xBAFB, 0xBE94) | none, but leaves if `DMCU_DPALT_DIS_BLOCK_REG` bit 0 is set |
| `RDPCSTX0_RDPCSTX_PHY_CNTL12` | 7 `RDPCS_PHY_DP_MPLLB_STATE` | set (0xBB9A) | 100,000 x 2 us |
| `DPCSTX0_DPCSTX_TX_CLOCK_CNTL`, `RDPCSTX0_RDPCSTX_CLOCK_CNTL` | 2 `SYMCLK_CLOCK_ON`; 10 `SYMCLK_DIV2_CLOCK_ON` | set after their enables (0xBBE4) | **none** |

`RDPCSTX_CLOCK_CNTL`'s `SRAMCLK_CLOCK_ON` (bit 14) is awaited **clear** after `SRAMCLK_EN` is set (0xB84A); the model
leaves it as written.

**Result:** all three end. Table 12 (setpixelclock 1.7): 530 instructions, 4 tables called (it calls the internal
table 77, the PHY's own sequence), 10 us of delays, 111 writes to 28 registers. Table 4 (digxencodercontrol 1.5): 31
instructions, 5 writes to 3 registers. Table 76 (dig1transmittercontrol 1.6): 286 instructions, 9 calls, 420 us,
23 writes to 13 registers.

| Table | What it writes |
|---|---|
| 12 | PHY A's `RDPCSTX0`: `PHY_CNTL0` to `PHY_CNTL14`, `PHY_FUSE0` to `3`, `CLOCK_CNTL`, `CNTL`, `SCRATCH`, `PLL_UPDATE_DATA`, and its control-register bus `RDPCS_TX_CR_ADDR`/`CR_DATA` (20 and 17 writes); `DPCSTX0_DPCSTX_TX_CLOCK_CNTL`; in DCCG `SYMCLKA_CLOCK_ENABLE` = 1, `PHYPLLA_PIXCLK_RESYNC_CNTL` = 0x101, `OTG1_PIXEL_RATE_CNTL` = 0 and `OTG1_PHYPLL_PIXEL_RATE_CNTL` = 0 |
| 4 | `DIG0_DIG_FE_CNTL` (three writes, last 0), `DIG0_DIG_CLOCK_PATTERN` = 0x1F, `DIG0_TMDS_CTL_BITS` = 0 |
| 76 | `DIG0_DIG_BE_CNTL` = 0x00020100 (mode 2, DVI; front end A), `DIG0_DIG_BE_EN_CNTL` = 1, `DIG0_DIG_LANE_ENABLE` = 0x10F, `UNIPHYA_LINK_CNTL`, `UNIPHYA_CHANNEL_XBAR_CNTL`, `RDPCSTX0`'s `PHY_CNTL3` (7), `PHY_CNTL6`, `PHY_FUSE0` to `3`, `RDPCSTX_CNTL`, `DPCSTX0_DPCSTX_TX_CNTL` |

All of them lie in the engine's window KRN grants (BAR 5 [0, 0x1B000), 213-KRN-0271); none needs the mailbox's page. The case asserts that every write lies on PHY A's path (DPCSTX0/RDPCSTX0, DIG0, UNIPHYA, PHYPLLA, OTG 1's pixel rate,
SYMCLKA) and none on the firmware's pipe 0, DIG E or PHY E. No table touches the SMU mailbox, DISPCLK or any OTG
timing. The register names are from `dcn_2_1_0_offset.h` and `dpcs_2_1_0_offset.h`.

What follows for the route (plans, not guarantees):
- **The tables reach PHY A's RDPCS and DPCS**, the PHY interface this survey left out of the proposed read as a likely
  hang. Under Linux the same path is driven for HDMI-A-1 (by the DMUB's own copy of these tables) without a hang, and
  the tables enable each clock before they use the block. Still, step 3's first run should log each table's name before
  it runs, as step 1 does for its batches.
- **Two waits have no bound of their own** (SRAM init done, the symbol clock on): on the machine a PHY that never answers
  would hold the CPU there. The interpreter's step limit bounds it (a run stops with `StepLimit` naming the offset).
- Table 4 leaves `DIG0_DIG_FE_CNTL` at 0, so the plan's own write of the front end's source afterwards is needed; table
  76 writes `DIG0_DIG_BE_CNTL` itself (the plan's earlier write of it is redundant, not wrong).

## Step 3 as code: first light in eight stages (213-DRV-0086)

`display/src/light.rs`, run only under the machine's `light` setting (213-DRV-0099; written in the stages of a bring-up
build one at a time at first): the route above as eight stages: 1 the OTG's clocks, 2 the pixel clock (table 12), 3 the 1080p60 timing, 4 the OPP's colour
squares, 5 the OTG started and its frame count seen to move, 6 the DIG front end (table 4), 7 the back end in DVI
mode, 8 the PHY (table 76) and the `DIG_START` pulse.

- **The pipe** is chosen from step 1's values (all seven batches read on the same boot, so that step 3 touches no
  register step 1 has not read): the one timing generator running and its OPP,
  the one enabled back end among PHYs A, B, D, E and its front end, the HUBPs following that generator, HPD 1's sense;
  then the lowest free OTG with its own OPP, and the lowest free front end that is not the firmware's back end's.
- **The guard** lets a write through only to the chosen pipe's blocks (OTG, ODM, VTG, OPP_PIPE, DPG, the two DIG
  blocks, UNIPHY, the PHY's DPCS/RDPCS, its PLL resync, the OTG's pixel rate, SYMCLK in DCCG) and refuses first the
  firmware's (the same blocks of its pipe and PHY, and the HUBP, DPP and MPCC of each HUBP that follows its OTG). The
  write path is its own trait, taking only a `Writable` the guard made; the interpreter's writes go through it too.
- **The firmware's pipe** (30 registers on the expected state, all read by step 1) is read before step 3 and after each
  stage; any change but of known status bits fails the stage. The status bits are whole fields by the DCN 2.1 header's
  masks: `OTG_BUSY`, `OPTC_DOUBLE_BUFFER_PENDING`, the DIG front end's metadata-missed flag, and `DCHUBP_CNTL`'s
  outstanding-request, in-blank, XRQ (0xF0000), timeout (0xF00000) and underflow (0x70000000) statuses. On the Ryzen,
  HUBP0's XRQ field reads F (step 1's run 5).
- **The HUBP that follows step 3's OTG** (on the Ryzen HUBP1: powered, blanked, `HUBP_VTG_SEL` 1) is never written; it
  must be blanked for step 3 to run, and its `DCHUBP_CNTL` is read after stages 5 to 8 under the same masks.
- **Undo** (of a failed stage and every one before it, last first):
  - first the off call: stage 2 calls table 12 with pixel clock 0 (as Display Core powers a PLL down), stage 8 table
    76's DISABLE;
  - then every register the stage wrote is put back;
  - then every register only the off call wrote, so all are as before the stage;
  - PHY A's control register bus is left as it is.

  The guard knows the two registers table 76's DISABLE writes outside the DIG blocks: `DPn_DP_LINK_CNTL` and
  `DPn_DP_DPHY_TRAINING_PATTERN_SEL` of the output's own DIG, both zeroed. So stage 8's off call runs to its end (on
  the model: 160 steps, 6 calls, 18 writes).

What the model showed about the undo, with the Ryzen's tables:
- Each of tables 12, 4 and 76 failing at any of its reads (231, 42 and 86 places on the model) is undone whole: every
  register as before (the bus aside), the firmware's pipe unchanged, the off calls run to their end. Table 76's one
  wait is the lanes' `TX_ACK` (0x2943 + 0xD8p). If it never comes, stage 8 fails at its time limit; its DISABLE waits
  for the same and stops too, and the restore still returns every register.
- Table 12's power-down call writes **nothing** when the stage stopped early (at the SRAM wait: 41 instructions, 0
  writes), and **14 writes** after a table 12 that ran to its end. So the restore of the stage's own writes, not the
  call, is what returns the registers to their state before step 3.
- A completed table 12 makes 37 of its writes through PHY A's control register bus (`RDPCS_TX_CR_ADDR`/`_DATA`: 20
  address and 17 data writes). The two registers are bare 16-bit fields (`dpcs_2_1_0_sh_mask.h`), and a write to the
  data register is itself the write into the PHY. So a restore cannot undo them: putting the data register back would
  write a stale value into the PHY. The undo leaves the bus as it is and says so in the log. What table 12 set inside
  PHY A stays until something rewrites it.

## HDMI-A-2, the second HDMI socket (213-DRV-0112)

`display` takes HDMI-A-2 (path 1: PHY B, DIG back end B, DDC line 1, HPD 2) when its HPD senses a monitor: alone, as the
first socket; with HDMI-A-1's, second, beside it on a pipe of its own (OTG2, DIG B, PHY B) and offered as the third
screen through slots 7 and 8 (213-DRV-0113, `display.wit` 1.5). A release does both; the build's `HDMI_A_2` and
`SECOND_HDMI` switches can hold it back for bring-up. DCN 2.1 has four pipes (`dcn21_resource.c`: four timing
generators, OPPs, HUBPs and DPPs), and the firmware powers all four ("Power" above). On the Ryzen, from starts through
Linux with PHY B set up already: HDMI-A-2 alone in 16 stages (boots 110 to 112), and beside HDMI-A-1 with DP-2's
desktop, three screens at once (release 202611271307, a bench build of those switches). A cold PHY B (table 12's long
path) has not run there.

- **Read first: step 1's batch 12**, after the eleven, whole in either order, never written: HPD1_ `DC_HPD_INT_STATUS` and
  `DC_HPD_CONTROL` (segment 2 dwords 0x1F1C, 0x1F1E), DIG1_ `DIG_FE_CNTL`, `DIG_BE_CNTL`, `DIG_BE_EN_CNTL` (0x2168, 0x21AF,
  0x21B0), `PHYPLLB_PIXCLK_RESYNC_CNTL` (segment 1, 0x41), `DC_I2C_DDC2_HW_STATUS`, `_SPEED`, `_SETUP` (0x1E9D, 0x1EA4,
  0x1EA5), `DC_GPIO_DDC2_MASK`, `_A`, `_EN`, `_Y` (0x28D4 to 0x28D7), `DC_GPIO_AUX_CTRL_5` (0x291D) and `PHY_AUX_CNTL`
  (0x28FF). The registers batches 1, 5, 7 and 11 read for HDMI-A-1, at B's instances, and the pads' I2C mode; no PHY's
  DPCS or RDPCS (section "a read proposed as safe"), never `DC_I2C_DATA`.
- **DDC2 is the I2C engine's line 1.** `acquire_i2c_hw_engine` takes `pool->hw_i2cs[line]` for the GPIO's DDC line
  (`dce_i2c_hw.c`); DCN 2.1's `hw_i2cs[1]` has `i2c_inst_regs(2)`: `DC_I2C_DDC2_SETUP`, `_SPEED` and `_HW_STATUS`
  (`dcn21_resource.c`, `dce_i2c_hw.h`), and `setup_engine` writes `DC_I2C_DDC_SELECT` = the engine's index, 1. DDC2's
  fields lie where DDC1's do (`dcn_2_1_0_sh_mask.h`).
- **The pads' I2C mode.** On DCN 2.x, `hw_ddc`'s I2C configuration also sets `DC_GPIO_AUX_CTRL_5.DDC_PADn_I2CMODE` = 1 and
  `PHY_AUX_CNTL.AUXn_PAD_RXSEL` = 1 for its pad (`ddc_regs.h` `DDC_REG_LIST_DCN2`, `hw_factory_dcn21.c`, `hw_ddc.c`).
  Step 2 does neither, on either line; DDC1's EDID was read on the Ryzen without them (213-DRV-0095). Batch 12 reads both
  pads' bits: an open question for DDC2 until it has.
- **The front end** is the output's own letter's when free: DIG B for PHY B, as Display Core pairs a link with its own
  DIG (`dcn10_find_first_free_match_stream_enc_for_link`, which DCN 2.1 uses, prefers `link_enc->preferred_engine`,
  DIGB for UNIPHY B, `dcn10_link_encoder.c`). For HDMI-A-1 this is front end A, as before.
- **The tables' parameters** come from the output: table 12 with `ATOM_COMBOPHY_PLL1` (21) and encoder byte 0x1E (UNIPHY,
  enum 2), table 76 with phy 1 (UNIPHY B), hpd_sel 2, dig_fe_sel 2, connector 0x0C. What the Ryzen's own tables write
  with them is not known: a host case runs them when `MIND_AMD_VBIOS` names the image.
- **The guard** refuses the other socket's blocks whatever the pipe: its DIG block (only `DIG_BE_CNTL`, `DIG_BE_EN_CNTL`
  and `DIG_LANE_ENABLE` when the chosen front end is that DIG), DP link registers, UNIPHY, DPCS/RDPCS, PLL resync,
  SYMCLK, HPD block and DDC line.
- **Table 12 writes one register of PHY A for every PHY.** Its first instruction sets `RDPCSTX0_RDPCSTX_PHY_FUSE0`'s
  `RDPCS_PHY_DP_MPLLB_V2I` (bits 18-19) to 2, keeping the other bits, whatever the PLL id (20 to 24 traced, the Ryzen's
  image on LEG9 on a model). Only then does it turn to the chosen PHY's own block. Our parameters are Display Core's
  (`resource_map_phy_clock_resources` and `find_matching_pll`: UNIPHY B takes PLL1, `ATOM_COMBOPHY_PLL1`).
  On HDMI-A-2's route that write is left unmade where the register holds the value already, as boot 66's `0xB008003E`
  does, and refused otherwise. No other write of tables 12, 4 or 76, or of their off calls, leaves HDMI-A-2's blocks.
  More sources (Linux v7.0, first 16 hex digits of SHA-256): `display/dc/resource/dce112/dce112_resource.c`
  1a9c10521915f81e, `display/dc/resource/dcn20/dcn20_resource.c` 8408c9d350ef9294,
  `display/dc/bios/dce112/command_table_helper2_dce112.c` 37cbef7de487824d, `display/dc/bios/command_table_helper2.c`
  f1e3020eea1b9b27.
- Sources added (Linux v7.0, first 16 hex digits of SHA-256): `display/dc/dce/dce_i2c_hw.c` 5e733d7ea46ad879,
  `dce_i2c_hw.h` 564cce137d26fa97, `display/dc/gpio/dcn21/hw_factory_dcn21.c` 91c7d9551313dc55, `display/dc/gpio/ddc_regs.h`
  be557c14bd8ad921, `display/dc/gpio/hw_ddc.c` 1d7050f023503344, `display/dc/resource/dcn10/dcn10_resource.c`
  996fe77254fada1c.

## The USB-C outputs: DisplayPort in alternate mode (213-DRV-0127)

Read on 2026-12-02 from Linux v7.0's source (below) and the VBIOS's tables above; nothing here has run on the machine
unless it says so. Both DisplayPort paths are USB-C connectors (encoder caps 0x10F: `ATOM_ENCODER_CAP_RECORD_HBR2_EN`,
`_HBR3_EN` and `_USB_C_TYPE`, which `bios_parser_get_encoder_cap_info` turns into `DP_IS_USB_C`). The maintainer's
2560x1600 monitor is on DP-2; DP-1 is the other USB-C socket, the same in every respect at its own instances.

| | DP-2 (path 4, the firmware's when its monitor is in at power-on) | DP-1 (path 3) |
|---|---|---|
| PHY, DIG back end | E: `UNIPHYE_*`, `DIG4_*`, `DP4_*` (DIG and DP blocks: stride 0x100 dwords from `DIG0_`/`DP0_`), `RDPCSTX4_`/`DPCSTX4_` (stride 0xD8) | D: `DIG3_`, `DP3_`, `RDPCSTX3_` |
| AUX engine | `DP_AUX3_*` (`AUX_CONTROL` segment 2 dword 0x1FA4; stride 0x1C from `DP_AUX0_` at 0x1F50) | `DP_AUX2_*` (0x1F88) |
| AUX/DDC pads | `DC_GPIO_DDC4_MASK` (0x28DC: `AUX_PAD4_MODE` bit 16), `DC_GPIO_AUX_CTRL_5.DDC_PAD4_I2CMODE` (bit 15), `PHY_AUX_CNTL.AUX4_PAD_RXSEL` (bits 16-17) | `DC_GPIO_DDC3_MASK` (0x28D8), `DDC_PAD3_I2CMODE` (bit 14), `AUX3_PAD_RXSEL` (bits 14-15) |
| HPD | pin 4: `HPD3_DC_HPD_INT_STATUS` (0x1F2C), `AUX_HPD_SEL` 3 | pin 3: `HPD2_` (0x1F24), `AUX_HPD_SEL` 2 |
| Alternate mode | `RDPCSTX4_RDPCSTX_PHY_CNTL6` (0x2CA6) | `RDPCSTX3_RDPCSTX_PHY_CNTL6` (0x2BCE) |
| VBIOS ids | encoder 0x21 (UNIPHY2), connector 0x13 (DisplayPort), table 76's `phyid` 4, `hpdsel` 4 | encoder 0x20 (UNIPHY1), connector 0x13, `phyid` 3, `hpdsel` 3 |

The AUX engine's index is the DDC line's (`engines[ddc_pin->pin_data->en]` in Display Core, `aux_regs[channel - 1]` in
`dcn21_link_encoder_create`): DDC4 is the engine at index 3.

**Who enters the alternate mode: the platform, not the display driver.** Nothing in `amdgpu` for DCN 2.1 negotiates USB
Power Delivery, enters DisplayPort alternate mode or sets a Type-C mux. The display driver only reads what the platform
(the board's PD controller and the SoC's firmware that owns the USB-C PHY) has set, in the PHY's `RDPCSTX_PHY_CNTL6`:
- `RDPCS_PHY_DPALT_DISABLE` (bit 17): 0 while the PHY's lanes are DisplayPort's (`dcn20_link_encoder_is_in_alt_mode`);
- `RDPCS_PHY_DPALT_DP4` (bit 16): 1 for four DisplayPort lanes, else at most two (USB 3 shares the connector;
  `dcn20_link_encoder_get_max_link_cap`);
- `RDPCS_PHY_DPALT_DISABLE_ACK` (bit 18): the driver's answer. To take the PHY (`dcn21_link_encoder_acquire_phy`): refuse
  if `DPALT_DISABLE` is 1, write the ACK 0, wait 40 us, refuse (and write the ACK back to 1) if `DPALT_DISABLE` became 1,
  then `RDPCS_PHY_DP_REF_CLK_EN` (bit 19) = 1. To give it back after the output is off (`dcn21_link_encoder_release_phy`,
  from `dcn21_link_encoder_disable_output` for a DP signal): the ACK 1, `DP_REF_CLK_EN` 0.
- After a plug, Display Core waits for the alternate mode at most 200 ms, 500 us apart, before reading the sink
  (`wait_for_entering_dp_alt_mode`, `link_detection.c`, for a PHY endpoint with `DP_IS_USB_C`).
- Renoir's resource sets `usbc_combo_phy_reset_wa`: before the first training of a plugged USB-C link, the PHY is enabled
  and disabled once (`apply_usbc_combo_phy_reset_wa`, `link_dp_capability.c`: "PHY will sometimes be in bad state on
  hotplugging display from certain USB-C dongle").
- The register block also has `RDPCSTX_DPALT_CONTROL_REG` (`RDPCS_ALLOW_DRIVER_ACCESS`, `RDPCS_DRIVER_ACCESS_BLOCKED`) and
  the `RDPCSTX_DMCU_DPALT_*` shadows; Display Core writes none of them (only the VBIOS's own table reads
  `DMCU_DPALT_DIS_BLOCK_REG`, above).

**What the host does need of the SMU:** on Renoir, Display Core tells the SMU the largest DisplayPort symbol clock in use
when a link's rate changes (`rn_notify_link_rate_change` → `VBIOSSMC_MSG_SetPhyclkVoltageByFreq`, message 0xA, the clock
in MHz rounded up, `rn_clk_mgr_vbios_smu.c`), through the display mailbox `display` already holds (`MP1_SMN_C2PMSG_67`, `_83`,
`_91`). It sets the PHY's voltage for that clock; TMDS outputs do not send it.

**The AUX channel** (`dce_aux.c`, `dce_aux.h`, `dcn21_resource.c`; DCN 2.1 has no `AUXN_IMPCAL`/`AUXP_IMPCAL`):
- *Initialized once per link* by Display Core (`enc2_hw_init`, `dcn10_aux_initialize`): `AUX_DPHY_RX_CONTROL0` =
  0x103D1110 and `AUX_DPHY_TX_CONTROL` = 0x21C7A (the defaults: this VBIOS's `dce_info` is 4.3 and has no golden table),
  `AUX_CONTROL.AUX_HPD_SEL` = the link's HPD (3 for DP-2), `AUX_LS_READ_EN` 0, `AUX_RX_RECEIVE_WINDOW` 0.
- *The pads in AUX mode* (`hw_ddc.c`, `GPIO_DDC_CONFIG_TYPE_MODE_AUX`): `AUX_PADn_MODE` = 1 in the line's
  `DC_GPIO_DDCn_MASK`, `DDC_PADn_I2CMODE` = 0. Step 1's batch 12 found pads 1 to 5 all in I2C mode
  (`DC_GPIO_AUX_CTRL_5` 0001F2AA) on a boot where the GOP had trained DP-2: what `AUX_PAD4_MODE` was then is not known.
- *The engine taken*: not if `AUX_ARB_CONTROL.AUX_REG_RW_CNTL_STATUS` is 2 (the DMCU holds it); `AUX_CONTROL.AUX_EN` set if
  clear, with `AUX_RESET` 1 then 0, each waited on `AUX_RESET_DONE`; then `AUX_SW_USE_AUX_REG_REQ` = 1 and the status
  must read 1 (software). Given back with `AUX_SW_DONE_USING_AUX_REG` = 1, `AUX_SW_USE_AUX_REG_REQ` = 0.
- *A request*: `AUX_INTERRUPT_CONTROL.AUX_SW_DONE_ACK` = 1; wait for `AUX_SW_STATUS.AUX_SW_DONE` 0; `AUX_SW_CONTROL`'s
  `AUX_SW_WR_BYTES` = 3 (+1 with a length, + the data of a write); `AUX_SW_DATA` written byte by byte: the first with
  `AUX_SW_INDEX` 0 and `AUX_SW_AUTOINCREMENT_DISABLE` 1, the next ones with it 0: the command nibble over address bits
  19-16, address 15-8, 7-0, length - 1, the data; then `AUX_SW_GO`. Commands: native write 0x80, native read 0x90, I2C
  write 0x00, I2C read 0x10, with 0x40 for middle-of-transaction (MOT).
- *The reply*: wait for `AUX_SW_DONE` 1 (Display Core waits up to 2400 us; the engine's own receive timeout is
  `AUX_DPHY_RX_CONTROL1.AUX_RX_TIMEOUT_LEN`/`_MUL`); `AUX_SW_HPD_DISCON` → the sink is gone; `AUX_SW_RX_TIMEOUT_STATE` or
  `AUX_SW_RX_TIMEOUT` → timeout; `AUX_SW_RX_INVALID_STOP`, `_RECV_NO_DET`, `_RECV_INVALID_H`/`_L` → an invalid reply;
  `AUX_SW_REPLY_BYTE_COUNT` 0 → invalid; else `AUX_SW_DATA` read back from index 0 with `AUX_SW_DATA_RW` 1: the reply
  code in the first byte's high nibble (0 ACK, 1 NACK, 2 DEFER for native; I2C's NACK 4 and DEFER 8 in the same nibble),
  then the data. Display Core retries a DEFER up to 6 times, a timeout 3, an invalid reply 2 (`dce_aux_transfer_with_retries`).
- *The EDID* is I2C over AUX at address 0x50: the offset written with MOT, then 16 bytes at a time read with MOT, the
  last without.

**The DisplayPort stream on DCN 2.1** (`link_dpms.c`, `link_dp_training*.c`, `dcn10_link_encoder.c`,
`dcn10_stream_encoder.c`, `dcn20_stream_encoder.c`, `dce_clock_source.c`, `command_table2.c`):
- *The pixel clock* is the OTG's DP DTO: VBIOS table 12 (setpixelclock 1.7) with `pll_id` `ATOM_DP_DTO` (11), encoder mode
  DP (0), the CRTC and the pixel clock (`dce112_program_pix_clk` for `CLOCK_SOURCE_ID_DP_DTO`, no resync after). The
  table writes `DP_DTOn_PHASE`/`_MODULO` and `OTGn_PIXEL_RATE_CNTL.DP_DTO0_ENABLE` (segment 1 dwords 0x81 + 4n, 0x82 + 4n,
  0x80 + 4n): the state step 1 found on the firmware's own OTG0.
- *No table 4 for DP*: the front end is `DIG_FE_CNTL.DIG_SOURCE_SELECT` = the OTG and the DP stream registers:
  `DP_PIXEL_FORMAT` (RGB, 8 bits a colour: encoding 0, depth 1), `DP_MSA_COLORIMETRY.DP_MSA_MISC0` (8 bits a colour, sRGB:
  0x20), `DP_MSA_MISC` bits 6 and 7 cleared, `DP_MSA_TIMING_PARAM1` to `4` (totals; active start from the sync's leading
  edge; sync widths with polarity 1 for negative; active size), `DP_SEC_FRAMING4.DP_SST_SDP_SPLITTING` 0.
- *The back end*: `DIG_BE_CNTL.DIG_MODE` 0 (DP) and the front end's bit; `DP_CONFIG.DP_UDI_LANES` = lanes - 1,
  `DP_DPHY_SCRAM_CNTL.DPHY_SCRAMBLER_ADVANCE` 1 (`enc1_configure_encoder`).
- *The PHY*: the PHY taken (above), then VBIOS table 76 (dig1transmittercontrol 1.6), ENABLE, `digmode` 0, the lane
  count, `symclk_10khz` = the link rate's symbol clock (code x 27 MHz: 1.62, 2.7, 5.4, 8.1 Gbit/s give 162, 270, 540,
  810 MHz), `hpdsel`, `digfe_sel`, connector 0x13. Lane drive: table 76 action 11 (`SETUP_VSEMPH`) with `dplaneset` = the
  DPCD's `TRAINING_LANEx_SET` byte (swing in bits 1-0, pre-emphasis in 4-3); `transmitter_control_v1_6` passes no lane
  select, so one call sets every lane. Off: table 76 DISABLE, then `DP_DPHY_TRAINING_PATTERN_SEL` 0,
  `DP_LINK_TRAINING_COMPLETE` 0, `DP_DPHY_INTERNAL_CTRL` 0, then the PHY given back.
- *Training* (8b/10b, DP 1.4): DPCD `0x102` = 0; `0x108` = 1; `0x107` = 0x10 (0.5 % down-spread) where `0x003` bit 0
  allows it; `0x101` = lanes | 0x80 (enhanced framing); `0x100` = the rate code. Clock recovery with `DPHY_TRAINING_PATTERN_SEL`
  0 (TPS1), `DP_LINK_TRAINING_COMPLETE` 0, `DPHY_BYPASS` 0, `DPHY_PRBS_EN` 0; the drive set; DPCD `0x102` = 0x21 and
  `0x103`-`0x106` in one 5-byte write; after 100 us (or `0x00E`'s interval x 4 ms) `0x202`-`0x207` read: done when each
  lane's `CR_DONE`; else the largest swing and pre-emphasis any lane asks for, capped so that their sum is at most 3; a
  failure at swing 3 or after five tries at the same swing. Equalization with TPS4 (pattern 3, DPCD 0x07) where `0x003`
  bit 7 says the sink has it, else TPS3 (2, DPCD 0x23) where `0x002` bit 6 does, else TPS2 (1, 0x22); after 400 us (or
  `0x00E`'s) done when every lane has `CR_DONE`, `CHANNEL_EQ_DONE` and `SYMBOL_LOCKED` and `0x204` bit 0 is set; a lost
  `CR_DONE` fails it; five tries. Then DPCD `0x102` = 0 and the source to video idle: `DP_LINK_FRAMING_CNTL`
  (`DP_IDLE_BS_INTERVAL` 0x2000, `DP_VBID_DISABLE` 0, `DP_VID_ENHANCED_FRAME_MODE` 1), `DPHY_SCRAMBLER_BS_COUNT` 0x1FF,
  `DP_LINK_TRAINING_COMPLETE` 1; 5 ms later the status read again. Display Core tries a link four times
  (`LINK_TRAINING_ATTEMPTS`).
- *The link's size*: the first of 1, 2, 4 lanes at RBR, then at HBR, HBR2, HBR3 whose `rate x lanes x 8` bits carry
  `pixel clock x 24` (`decide_dp_link_settings`), within the sink's `0x001`/`0x002`, the board's HBR3 and the alternate
  mode's lanes.
- *Unblank* (`enc2_stream_encoder_dp_unblank`): `DP_VID_M_N_GEN_EN` 0, `DP_VID_N` 0x8000, `DP_VID_M` = 0x8000 x pixel
  clock / symbol clock, `DP_VID_M_N_GEN_EN` 1; `DP_VID_STREAM_ENABLE` 0 and `DP_VID_STREAM_STATUS` awaited 0; `DIG_START`
  1, 1 us, 0; `DP_STEER_FIFO_RESET` 1, 10 us, 0; 100 us; `DP_VID_STREAM_ENABLE` 1.
  Blank: `DP_VID_STREAM_DIS_DEFER` 2, `DP_VID_STREAM_ENABLE` 0, `DP_VID_STREAM_STATUS` awaited 0, `DP_STEER_FIFO_RESET` 1.

Sources added (Linux v7.0, first 16 hex digits of SHA-256): `display/dc/dcn21/dcn21_link_encoder.c` 33eaa4e5341597fc,
`display/dc/dio/dcn20/dcn20_link_encoder.c` 921616777001550a, `display/dc/dio/dcn20/dcn20_stream_encoder.c`
6b0ad29ddeea3617, `display/dc/dce/dce_aux.c` 00f35c65631a0aef, `display/dc/dce/dce_aux.h` f51d9d651200fb20,
`display/dc/link/link_detection.c` 1ec96cf5658936a8, `display/dc/link/link_dpms.c` 8b2e110a16df7eb2,
`display/dc/link/protocols/link_dp_training.c` a6c055aef305567a, `link_dp_training_8b_10b.c` 39641d05de308eb1,
`link_dp_capability.c` 8a32444b27309621, `display/dc/bios/bios_parser2.c` 4e6695e9300df2cb,
`display/dc/clk_mgr/dcn21/rn_clk_mgr.c` 7fc52a3c89b770c8 (`rn_clk_mgr_vbios_smu.c` fe95011e0942d513, above). The DPCD's addresses and bits are the VESA
DisplayPort standard's, as Linux's `drm_dp.h` names them.

**What the Ryzen's tables write in DP mode** (213-DRV-0127, `tests/display_dp_host.rs` with `MIND_AMD_VBIOS`, on LEG9
against a register model; PHY E's statuses answered as the first-light case answers PHY A's; nothing ran on the machine):
- *Table 12 with `ATOM_DP_DTO`* for OTG 2 at 268.5 MHz: 52 steps, 3 writes: `OTG2_PIXEL_RATE_CNTL` 0, `DP_DTO2_PHASE` =
  0x1000FC20 (the pixel clock in Hz), `OTG2_PIXEL_RATE_CNTL.DP_DTO0_ENABLE` 1. **It never writes `DP_DTO2_MODULO`**: the
  DTO's reference (DPREFCLK in Hz) must already be in the modulo, so step 1's USB-C batch reads every OTG's phase and
  modulo; Display Core on later engines writes the modulo itself (`dcn31_program_pix_clk`).
- *Table 76 ENABLE*, DP, 4 lanes, HBR (`symclk_10khz` 27000), HPD 4, DIG E: 596 steps, 12 calls, 430 us, 50 writes:
  `DIG4_DIG_BE_CNTL` (mode DP, front end E), `DP4_DP_CONFIG` = 3 (four lanes: the table writes it too), `DIG4_DIG_BE_EN_CNTL`,
  `DIG4_DIG_LANE_ENABLE` = 0xF, `UNIPHYE_LINK_CNTL` and `_CHANNEL_XBAR_CNTL`, PHY E's `DPCSTX4`/`RDPCSTX4` (its PLL set-up
  through `PHY_CNTL7`-`14` and the lanes' requests in `PHY_CNTL3`), `RDPCSTX4_RDPCSTX_PHY_CNTL6`'s lane power states and PLL
  enables (bits 0-15; the alternate-mode bits 16-19 kept), `SYMCLKE_CLOCK_ENABLE` = 1; and once **PHY A's
  `RDPCSTX0_RDPCSTX_PHY_FUSE0`** (`RDPCS_PHY_DP_MPLLB_V2I` = 2), the write table 12 makes for every PHY (213-DRV-0112):
  with PHY A the firmware's, `display` leaves it unmade where the register holds the value and refuses it otherwise (0126).
  Until phase 2 the guard did so for table 12's write only, and a DP run's table 76 would have been refused at stage 8
  (seen on the model with the Ryzen's own image, 2026-12-12); a DP run now leaves table 76's write the same way.
- *Table 76 SETUP_VSEMPH* (`dplaneset` 0x09: swing 1, pre-emphasis 1): 107 steps, 4 writes, one per lane, to PHY E's
  `RDPCSTX4_RDPCSTX_PHY_CNTL15`-`17`/`CNTL14` (segment 2 dwords 0x2CAF-0x2CB2).
- *Table 76 DISABLE*: 220 steps, 28 writes, all on PHY E's path, DIG E and DP E (`DP4_DP_LINK_CNTL`,
  `DP4_DP_DPHY_TRAINING_PATTERN_SEL` zeroed as for HDMI), `SYMCLKE` off, the lanes powered down in `PHY_CNTL6` (bits 0-15).

**What the firmware leaves on the USB-C outputs** (213-DRV-0127, step 1's batch 15 and the AUX read under MIND Core on
the Ryzen, release 202612021324, 2026-12-02, the USB-C monitor on at power-on, so the GOP's own pipe drives DP-2):
- *DP-2*: HPD 4 senses, enabled. `DP_AUX3`: enabled (`AUX_CONTROL` 01340101: `AUX_EN`, `AUX_LS_READ_EN`, `AUX_HPD_SEL` 3),
  held by nobody, its last transfer's status left (`AUX_SW_STATUS` 01000001); `AUX_DPHY_TX_CONTROL` 00021C4D,
  `AUX_DPHY_RX_CONTROL0` 103D1110 (Display Core's default), `_RX_CONTROL1` 00004500. The DDC4 pads in AUX mode
  (`DC_GPIO_DDC4_MASK` CF410000) **while `DDC_PAD4_I2CMODE` reads 1** (`DC_GPIO_AUX_CTRL_5` 0001F2AA, every pad's bit set):
  the GOP trained and runs the link with it so; `display`'s AUX session clears it for its transfers, as Display Core does,
  and puts it back.
- *DIG E and DP4*: the back end enabled in DP mode from front end E, which takes OTG 0; trained, four lanes, the stream on,
  M/N 32644/32768 measured by the hardware, MSA 2720x1646 total, 112/43 start, 2560x1600 active.
  `DP_DPHY_TRAINING_PATTERN_SEL` is left at 2 (TPS3), with training complete.
- *PHY E*: `RDPCSTX4_RDPCSTX_PHY_CNTL6` 00194444: DisplayPort's lanes (`DPALT_DISABLE` 0), four of them (`DPALT_DP4`),
  no acknowledge, the reference clock on and requested; the four lanes' power states and PLL enables set. The read did
  not hang the machine.
- *The DP DTOs*: OTG 0's on with phase 0x1000FC20 (268.5 MHz); **every OTG's modulo is 0x23B21B78 (598.875 MHz, DPREFCLK)**,
  so table 12's phase alone suffices on a free OTG.
- *The sink* (over AUX3: 24 requests, no DEFER, no retry, 13.8 ms): DPCD 1.2, at most HBR2 on four lanes, enhanced framing,
  TPS3, no TPS4, down-spread; **the GOP trained it at HBR on four lanes** (0x100 0A, 0x101 84), every lane CR, EQ and locked,
  aligned, power D0: the link `dp::choose` picks for 2560x1600 at 268.5 MHz. Its EDID (two blocks) read over
  I2C-over-AUX.
- *DP-1*: no sink; `DP_AUX2` off (`AUX_CONTROL` 01040000), the DDC3 pads not in AUX mode; its DIG, DP block and PHY not read.
