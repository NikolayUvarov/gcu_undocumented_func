# Allwinner A733 HDMI output: DE 3.5.2, TCON TV, DesignWare HDMI 2.0 TX and its PHYs — 205-DRV-0142

What MIND knows about the A733's HDMI path, from which source, and what the Orange Pi 4 Pro showed on 2026-12-16.
`sunxi_display/src/a733.rs` and `sunxi_display/src/main.rs` (its A733 path) are written from it; `tests/a733_hdmi_host.rs`
checks the steps, which is not evidence about the chip (MC-12.1, MC-12.2). Board logs are private, on LEG9 in
`~/mind-wt/a733-notes/`, named here by their SHA-256 prefix.

## Sources

| Source | Licence | Used for |
|---|---|---|
| The pinned firmware's `SunxiHdmiDxe.c`, edk2-a733 `408c9cb0` (`7b4667b9…`) | BSD-2-Clause-Patent | The register order and the live 1080p60 values it lights with; the blocks' addresses; the clocks it opens |
| `tools/a733_firmware/display_mode.h` (this repository) | the repository's | The DDC master's EDID read (`MindDdcRead`) |
| `orangepi-xunlong/linux-orangepi` `3de7a14a`, `bsp/drivers/drm/sunxi_device/hardware/lowlevel_hdmi20/`: `phy_top.c` (`a91fe21d…`), `phy_snps.c` (`f9469bbc…`) | GPL-2.0-or-later | The top PHY's PLL table and field layout; the Synopsys PHY's sun60i rows (facts only) |
| the same tree, `lowlevel_tcon/tcon_tv_reg.c` (`8cb08c7c…`), `tcon_tv_reg.h` (`c517868e…`) | GPL-2.0-or-later | TCON TV's fields, the start delay and the fill window (facts only) |
| the same tree, `lowlevel_de/ovl/de_ovl_platform.c` (`56b91d70…`), `scaler/de_scaler.c` (`0194efea…`), `scaler/de_scaler_type.h` (`c7158644…`), `scaler/de_scaler_table.c` (`c6bdd0be…`) | GPL-2.0-or-later | VCH0's channel and scaler places, the ASU's words, the step and phase formats, the coefficient format (no table taken) |
| The board's device tree as the firmware hands it (`a733-trial16/BOARD.DTB`) | — | The nodes and their sizes |

No code, comments or tables of the GPL sources are in the repository; THIRD_PARTY.md names them.

## Blocks

| Block | Node (compatible) | Base | Size |
|---|---|---|---|
| Display engine 3.5.2 | `allwinner,display-engine-v352` | 0x05000000 | 4 MiB |
| TCON TOP 1 (`vo1`) | `allwinner,tcon-top1` | 0x05510000 | 4 KiB |
| HDMI: the DesignWare TX (byte registers) and, 0xE0000 above it, Allwinner's top PHY | `allwinner,sunxi-hdmi` | 0x05520000 | 1 MiB |
| TCON TV 0 (`tcon3`) | `allwinner,tcon-tv` | 0x05730000 | 4 KiB |

Clocks, resets and power domains (from `SunxiHdmiDxe.c`, all left on by the firmware):
- PCK power domains 1 (DE) and 10 (HDMI/VO1).
- CCU 0x1680 (CEC), 0x168C (bus HDMI and its main, sub and HDCP resets), 0x1694 (HDCP ESM), 0x1604 (TCON TV 0).
- CCU 0x16CC (DPSS TOP1), 0x16EC and 0x16E4 (video-out resets), 0x1690 (the controller's 24 MHz register clock).
- RTC-CCU 0x14 bit 17.
- SYSCFG 0x160 bit 12 (resistor calibration).
- TCON TOP1 +0x00 bit 3 clear (TV0 clocked from the HDMI PHY), +0x20 bits 20 and 28.
- PLL_DE at CCU 0x2E0 (600 MHz), DE clock 0xA00, its gate 0xA04, RST_BUS_DE_SYS 0xA74 bit 16.

## The firmware's mode as MIND finds it

Read by `sunxi_display` on three boots (`31967b25…`, `c8534c2c…`):
- TCON TV: 1920x1080 with totals 2200x1125.
- Top PHY PLL 0xE80F5A00.
- PHY_STAT0 0xF3: TMDS lock, hot-plug and receiver sense on all four lines.
- DE top's output size 0x0437077F.
- VCH0 layer 0: attributes 0xFF008405, size 0x0437077F, pitch 7680, at 0xFC000000 (the boot screen); blender 0x101.

The ASU's control word at boot was not recorded: the log line was cut at logd's 200 bytes.

## DE 3.5.2 (offsets from 0x05000000)

| Offset | Register | 1080p value |
|---|---|---|
| 0x8108 | DE top: output size (H-1 << 16 \| W-1) | 0x0437077F |
| 0x810C | DE top: written 1 after the sizes (the firmware writes it so; taken here as the commit) | 1 |
| 0x100000 | VCH0's channel (`DE_CHN_OFFSET_BASE`) | |
| 0x101000 | VCH0 layer 0 attributes (bit 0 on; XRGB8888) | 0xFF008405 |
| 0x101004 / 0x10100C / 0x101018 | layer size, pitch, address | 0x0437077F, 7680, the buffer |
| 0x1010E8 | VCH0 overlay window size | 0x0437077F |
| 0x104000 | VCH0's scaler, the ASU (channel + `CHN_SCALER_OFFSET` 0x4000) | |
| 0x281000 | blender control (pipe 0 on, from channel 0) | 0x101 |
| 0x281004 / 0x281008 / 0x28108C / 0x281090 | background, pipe 0 input size, output size, (0x03010301) | |
| 0x285018 / 0x28501C | formatter | 5, 0x00300100 |

**The ASU** (`struct asu_reg`, offsets from 0x05104000):
- Control +0x00; written 0x111 to run, 0 to bypass.
- +0x04 global alpha, +0x10 mode (line-buffer mode in bit 16), +0x20 direction threshold (0x280414).
- +0x40 output size, +0x50 Y input size, +0x54/+0x58 Y steps, +0x60/+0x64 Y phases.
- +0x70..+0x84 the same for C.
- Six tables of 32 phases at +0x100, +0x200, +0x300, +0x400, +0x500, +0x600: Y horizontal taps 0–3 and 4–7, Y
  vertical taps 0–3, then the same three for C.
- A step is the ratio in 19 fraction bits, shifted left 1 (1.5 → 0x180000).
- A table word is four signed taps, tap 0 in the low byte, summing to 64. An 8-tap phase 0 centres on tap 3, a 4-tap
  phase 0 on tap 1.
- The line buffer holds 4096 RGB pixels, 2048 in two-line mode. An output up to 2048 wide uses mode 0.

## TCON TV 0 (offsets from 0x05730000, `tcon_tv_reg.h`; sun60i)

| Offset | Field | 1080p value |
|---|---|---|
| 0x000 | global enable | 0x80000000 |
| 0x088 / 0x08C | I/O polarity / tri-state | 0x07000000 / 0x0FFFFFFF |
| 0x090 | control: source (bits 0–1, 0 = DE), start delay (bits 4–8), interlace (20), enable (31) | 0x800001F0 |
| 0x098 | basic 1, on sun60i: VT × 2 (bits 0–16), VIC 39 (31) | 0x8CA |
| 0x09C | basic 2: W-1 << 16 \| H-1 | 0x077F0437 |
| 0x0A0 | basic 3: HT-1 << 16 \| (HSYNC + HBP - 1) | 0x089700BF |
| 0x0A4 | basic 4: VT × 2 << 16 \| (VSYNC + VBP - 1) | 0x08CA0028 |
| 0x0A8 | basic 5: HSYNC-1 << 16 \| VSYNC-1 | 0x002B0004 |
| 0x304 / 0x308 | fill window: (VT + 1) << 12, VT << 12 | 0x466000 / 0x465000 |
| 0x338 / 0x33C | I/O tri-state off (the reset tri-states all outputs) | 0 / 0 |

Start delay = min(VT - H - 5, 31).

## DesignWare HDMI 2.0 TX (byte registers from 0x05520000)

- **Frame composer.**
  - 0x1000 INVIDCONF 0x78: HDMI, both syncs and DE active high, progressive.
  - 0x1001/02 active width; 0x1003/04 horizontal blanking; 0x1005/06 active height; 0x1007 vertical blanking.
  - 0x1008 horizontal front porch; 0x100A horizontal sync; 0x100C vertical front porch; 0x100D vertical sync.
  - 0x1011–0x1016: 0x0C 0x20 0x01 0x0B 0x16 0x21.
  - AVI: 0x1018 0x01, 0x1019 0x4C, 0x101A 0xA8 (ITU-R 709, 16:9), 0x101B 0x08, 0x101C VIC.
  - Packets: 0x1025 0x10, 0x1029 0x03, 0x102A 0x1B, 0x1030 0x0C.
  - Video sampler 0x0200 0x01, 0x0201 0x07. Packetizer 0x0802 0x07, 0x0804 0x47.
  - After a change, 0x1000 is written back as read (`dw_fc_iteration_process`).
- **Main controller.** MC_CLKDIS 0x4001 = 0x40, MC_SWRSTZREQ 0x4002 bit 1 (TMDS soft reset), MC_FLOWCTRL 0x4004 = 0,
  MC_PHYRSTZ 0x4005 bit 0 (PHY reset asserted).
- **PHY.**
  - PHY_CONF0 0x3000: bits 5 SVSRET, 4 PDDQ, 3 TXPWRON, 2 ENHPDRXSENSE, 1 SELDATAENPOL.
  - PHY_STAT0 0x3004: bit 0 TX PHY lock, bit 1 HPD, bits 7–4 receiver sense.
  - The PHY's I2C master: slave 0x3020 (0x69), address 0x3021, data 0x3022/23, operation 0x3026 (0x10 write), status
    IH_I2CMPHY_STAT0 0x0108 (bit 0 error, bit 1 done). JTAG_PHY_CONFIG 0x3034 = 0x10 selects I2C.
- **The Synopsys PHY at 8 bits a colour** (`phy_snps.c`'s sun60i rows):

  | Pixel clock | 0x06 | 0x10 | 0x11 |
  |---|---|---|---|
  | 74.25 MHz | 0x0002 | 0x1142 | 0x0214 |
  | 148.5 MHz | 0x0001 | 0x2080 | 0x020A |

  Drive, up to 165 MHz: 0x19 = 0x0007, 0x0E = 0x8160, 0x09 = 0x8188. The firmware's 1080p writes are exactly the 148.5
  row and this drive row.
- **The DDC master** (EDID):
  - Reset: SOFTRSTZ 0x7E09 = 0. DIV 0x7E07 = 0.
  - SCL high count 0x7E0B/0C = 221, low count 0x7E0D/0E = 245 (standard mode at 24 MHz).
  - Interrupt controls 0x7E05/06 = 0. The CPU interrupt muted: IH_MUTE_I2CM_STAT0 0x0185 = 3.
  - Slave 0x7E00 = 0x50, segment address 0x7E08 = 0x30, segment pointer 0x7E0A = 0.
  - Per byte: clear IH_I2CM_STAT0 0x0105, address 0x7E01, operation 0x7E04 = 1 (read). Poll 0x0105 bits 0–1:
    2 done, 1 error. Then the data at 0x7E03.
  - Byte 126 gives the extension count.

## Top PHY (from 0x05600000, `phy_top.c`)

- **+0x20, the PLL:** bit 1 input ÷2, bit 5 lock model, bits 6–7 unlock model, bits 8–15 N, bits 16–22 P0, bit 27
  output gate, bit 29 lock check, bit 30 LDO, bit 31 enable.
- **+0x24:** bit 7 level-shifter gate, bit 8 clear (the pixel clock from the PHY PLL).
- **+0x28 / +0x2C / +0x30:** LDO and two pattern words.
- **+0x40 bit 0:** locked.
- **Rows from the 26 MHz DCXO** (the board's):

  | Pixel clock | +0x20 | +0x28 | +0x2C | +0x30 |
  |---|---|---|---|---|
  | 74.25 MHz | 0xE81F5A00 | 0x00035000 | 0x80000000 | 0x30000000 |
  | 148.5 MHz | 0xE80F5A00 | 0x00035000 | 0x80000000 | 0x30000000 |
  | 297 MHz | 0xE807B602 | 0x00035000 | 0 | 0x30000000 |

  The table also has 13.5, 27, 54, 65, 108, 185.625, 371.25 and 594 MHz. The 297 MHz row's value equals the register
  Codex captured from Linux driving 3440x1440 (205-DRV-0142, 2026-12-12). That Linux uses this table here is an inference
  from that match.
- **The firmware's order:** output gate off; +0x24 bit 8 clear; factors; +0x28–0x30; enable and LDO; level shifter;
  lock check; lock waited (200 × 100 µs); 20 µs; output gate on.

## Re-timing a running output (what `sunxi_display` does)

1. TCON TV off.
2. PHY reset, PDDQ, TXPWRON off.
3. The frame composer's bytes, then MC_FLOWCTRL, MC_CLKDIS, and the TMDS soft reset.
4. The top PHY PLL in the firmware's order. The lock check is turned off around the new factors, with a 1 ms pause,
   so an old lock is not read.
5. The Synopsys PHY: SVSRET toggled, reset released, its six writes, then powered and waited for TMDS lock.
6. TCON TV's words, then enabled from the DE.
7. The DE: either the sizes (and the ASU off), or the boot screen kept on the layer, the ASU scaling it, and the mode on
   the blender and DE top. Then the commit, and the frame composer's iteration.

A failed step puts 1080p60 back by the same steps.

## On the board (2026-12-16)

- **Display boot** (`31967b25…`, `7d04f1c7…`): 1080p60 to 720p60 in 82 ms.
  - Read back: TCON TV 1280x720 with totals 1650x750, PLL 0xE81F5A00, PHY_STAT0 0xF3.
  - Without the scaler, the capture stick showed the boot screen's top-left 1280x720.
- **EDID boot** (`c8534c2c…`, `208b428c…`):
  - `A733 EDID (256 BYTES) OF "HDMI TO USB": PREFERRED 1920x1080 AT 148500 KHZ (TOTAL 2200x1125)`. The mode was kept.
  - At 45.7 s, 720p set in 52 ms with the ASU on (0x111, output 0x02CF04FF) and the layer at 1920x1080.
  - The stick's frames show the whole screen at both modes, the camera mark at its top right included.
- **Scaler taps:** this driver's own tent, as wide as the ratio, summing to 64. At 320x240 capture no artefact was seen.

## Limits and negative results

- `display.wit` 1.6's flip buffers must keep the first screen's shape, so they cannot carry a smaller mode.
- Tasks size themselves from `BootInfo`. A screen laid out at 1280x720 needs `BootInfo` at that size from boot, which is
  asked of KRN (`KRN/2026-12-16T1445Z-MOB-request-a733-display-in-init-and-a-720p-boot-screen.md`).
- The firmware's GOP offers one mode, 1920x1080 (`SunxiSimpleFbGopDxe.c`: MaxMode 1).
- Only the 74.25 and 148.5 MHz modes have both rows here. The maintainer's monitor wants 3440x1440 at 324 MHz nominal,
  run by Linux at 297.375 MHz (`e807b602`). Its PHY rows above 165 MHz are not taken yet.
- Not seen yet: hot-plug, audio infoframes, the maintainer's monitor.
