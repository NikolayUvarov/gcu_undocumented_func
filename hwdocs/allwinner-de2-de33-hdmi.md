# Allwinner display: the H5's DE2 and the H616's DE33, TCON and DW-HDMI

**Scope:** `sunxi_display` and the kernel's and `init`'s parts on the maintainer's Orange Pi Zero Plus 2 (H5) and Orange Pi Zero 3 (H618), both on a Lenovo P24h-10 over HDMI, 2026-11-30 to 2026-12-13. Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** Allwinner's "DE2.0 Specification" v1.0 (2018-01-23, read from a Web Archive copy on 2026-11-30); the H5 datasheet v1.0 (2016), chapter 7.2; the H616 user manual v1.0, 7.1.6.15 (not in the repository); Linux's `sun8i_mixer`, `sun8i_ui_layer`, `sun4i_tcon`, `sun8i_tcon_top`, `dw-hdmi` and the H616 CCU; Jernej Skrabec's `sun4i-drm-refactor` tree and DE33 series (2026-05-09) for the H616's display blocks, which no published tree has; U-Boot v2026.10's `sunxi_de2.c`, `sunxi_dw_hdmi.c`, `dw_hdmi.c`; MIND Core's `sunxi_display/` (`de2.rs`, `flip.rs`, `de33.rs`, `tcon.rs`, `hdmi.rs`, `ccu.rs`, `mode.rs`); [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done), [100004-DRV-0122](../issues/100004-DRV-0122-the-zero-3s-hdmi-display.md), [100004-DRV-0125](../issues/100004-DRV-0125-a-tear-free-screen-on-the-h5.md), the KRN issues named. **Status words** as in [allwinner-h5.md](allwinner-h5.md).

## H5: DE2.0, TCON TV, DW-HDMI with Allwinner's H3 PHY

### Blocks

| Block | Address | Note |
|---|---|---|
| DE clocks | 0x01000000 (0x10000) | `sun50i-h5-de2-clk` |
| Mixer 0 | 0x01100000 (0x100000) | GLB +0, BLD +0x1000, OVL_V (channel 0) +0x2000, OVL_UI channels 1–3 at +0x3000, +0x4000, +0x5000 |
| TCON TV | 0x01C0C000 (0x1000), SPI 86 | `sun8i-h3-tcon-tv` |
| DW-HDMI, PHY | 0x01EE0000, 0x01EF0000 | |

- No other node shares the mixer's or the TCON's page. *source*.
- **GLB:** GLB_CTL +0 (EN; "all registers in GLB are not double buffer"), GLB_STS +4, **GLB_DBUFFER +8** (bit 0 DOUBLE_BUFFER_RDY, "self-cleared … after update"), GLB_SIZE +0xC. **OVL_UI channel 1, layer 0:** ATTR +0 (EN; format 12:8, 4 = XRGB8888; bit 23 separate fields), MBSIZE +4, COOR +8, PITCH +0xC, TOP_LADD +0x10, BOT_LADD +0x14, TOP_HADD +0x80 (layer 0 in bits 7:0: 40-bit addresses), SIZE +0x88; "all registers in OVL_UI are double buffer". *source*.
- **TCON TV:** GCTL bit 31; GINT0 bit 14 the vertical-blank flag ("asserted during the vertical no-display period every frame"), bit 30 its enable; TCON1_CTL +0x90 (enable, START_DELAY 8:4); BASIC0 +0x94 the source size; BASIC4 +0xA4 VT in half lines (28:16) and VBP (11:0). **+0xFC holds the current line in 11:0** (field polarity bit 28, FIFO underflow bit 30); the H5 datasheet omits this register, and its meaning comes from the H616 manual's TV_DEBUG_REG. *source*.

### What U-Boot leaves

Read at U-Boot's prompt, 2026-11-30, a `fast-test` afb3a8e54 card (*board*, MOB-0018):
- PLL_VIDEO (CCU +0x10) 0x91000900: on, locked, N 10, M 1: **240 MHz**, the nearest below the monitor's 241.5 MHz that U-Boot's `sunxi_dw_hdmi_pll_set` finds with N ≤ 128. PLL_DE (+0x48) 0x91002301: 432 MHz. DE_CLK (+0x104) 0x81000000; TCON0_CLK (+0x118), HDMI_CLK (+0x150), HDMI_SLOW (+0x154) 0x80000000 each.
- TCON: GCTL 0x80000000; GINT0 0x00005000 (the blank flag set, no interrupt enabled); TCON1_CTL 0x800001E0 (start delay 30); BASIC3 0x0A9F006F (HT 2720, HBP 112); BASIC4 0x0B920025 (VT 2962 half lines = 1481, VBP 38); BASIC5 0x001F0004. The line register read three times moved (0x200001EE, 0x2000009C, 0x30000505); bit 29 was set each time and is not explained.
- Mixer 0 on at 2560x1440; UI channel 1 ATTR 0x401, pitch 10 240, address 0x5E000000.
- The H3 PHY: ANA_CFG1–3 0x01FFFF7F, 0x8063B000, 0x0F8246B5 (U-Boot's single setting above 148.5 MHz); ANA_STS 0x000AFEF0 (calibrated). The DW-HDMI: FC_INVIDCONF 0x38 (HDMI mode; H sync high, V sync low); PHY_STAT0 0x02 (HPD high; the lock bit is the Synopsys PHY's and stays 0 here, *guess*); MC_CLKDIS 0x74.
- **Quirk:** U-Boot leaves the DW-HDMI's register address scrambling on; reading it needs the unscramble at 0x01EF0014, which MOB-0018 set for its reads and cleared after.
- **EDID**, read over the H5's DDC by hand: 256 bytes, both checksums right; Lenovo P24h-10, EDID 1.3 with an HDMI block; DTD1 2560x1440 at 59.95 Hz, 241.5 MHz (CVT-RB, 2720x1481); DTD2 1920x1080 at 60 Hz, 148.5 MHz. U-Boot takes DTD1. U-Boot's UEFI has no EDID protocol, so the loader logs `GOP 0: NO EDID` and keeps the firmware's mode.

### Timing, measured

`THE TCON SCANS 1481 LINES, 1440 SHOWN, START DELAY 30, A LINE EVERY 11332 NS (59.587 HZ, MEASURED)`: 2720 pixels at 240 MHz = 11.33 µs a line, 16.78 ms a frame. *board*, release 202612071704 (branch 541283cda).

### The frame buffer and the cache

- At 0x5E000000, 14 745 600 bytes (pitch 10 240), reserved in the map and kept out of the frame pool. *board*.
- **Negative result:** mapped Normal write-back, the picture showed stale pieces of older frames and jerks (`fast-test` e8898914f): the DE reads DRAM past the CPU's caches. Since [100004-KRN-0313](../issues/100004-KRN-0313-a-framebuffer-mapped-non-cacheable-on-aarch64.md) every aarch64 frame buffer is Normal non-cacheable for programs; on a card with it (`fast-test` 4bf0644cf) "the picture is sharp". *board*.
- **Negative result:** single-buffered, whole-screen redraws tear: `2 FRAMES IN 1000 MS, LONGEST 66 MS … 6613984 PIXELS WRITTEN`, about four scan-outs per redraw. The compositor already wrote only the changed spans, so drawing less would not help (messages `APP/2026-11-30T2025Z-MOB-wm-redraws-the-whole-1440p-screen-twice-a-second-on-the-h5.md`, `APP/2026-11-30T2027Z-MOB-follow-up-…`). A static background did not tear. *board*.

### The flip at vertical blank

- **Mechanics** (*main* `flip.rs`, *host* 14 cases): at start the driver writes nothing and checks the mixer, the layer (XRGB8888, one field, the frame buffer's or a region buffer's address), TCON channel 1 with as many lines as the screen, and a moving line counter; it measures the line period over 512 lines three times and keeps the middle. A flip is refused while RDY = 1; otherwise it writes TOP_LADD, then GLB_DBUFFER = 1, and counts as taken when RDY reads 0. TOP_HADD stays 0. If no flip is taken within three frame starts, the layer goes back to buffer 0 and flips stop.
- **Grants** ([100004-KRN-0319](../issues/100004-KRN-0319-the-h5s-flip-grants-for-sunxi-display.md)): the first 16 KiB of mixer 0 (the driver uses 0x3090 bytes), the TCON's page (lent writable, as no read-only MMIO kind exists; the driver only reads it) and two back buffers of 14 745 600 bytes from the frame pool below 4 GiB, uncached, kept across restarts. *main*.
- **Seen with the flip loop** (branch 409e9307a, not in `main`): `FIRST FLIP: BUFFER 1 SCANNED AFTER 1 FRAME STARTS, IN 15786 US`; ten minutes of 3344–3482 flips, 0 missed, the longest wait 58 597 µs (202612071704); 3371 flips a minute, 0 missed, with the compositor drawing 98 frames a minute (202612130947). That tens of thousands of flips were taken with no give-up implies RDY self-clears after the load on the H5 (*guess*, not stated in a record).
- **Negative result:** zero missed flips did not mean no tearing: the maintainer still saw tearing when moving windows on 202612071704, and the landing was withdrawn. Cause not found. *board*.
- **Negative result:** a spinning 50 µs poll cost `sunxi_display` 4.6 million calls and 298 ticks in about 20 s; a sleeping poll (f4eb2ac8e, branch) 13 846 calls and 7 ticks. *board*, branch record.
- **Negative result:** with the remote marks on, the compositor added their box to the damage every pass, so about 56 flips a second carried unchanged frames ([100004-KRN-0380](../issues/100004-KRN-0380-the-remote-marks-damage-only-when-they-change.md) fixes it in `main`; not run on the board).
- **Negative result:** an HDMI unplug and replug on 2026-12-13: the driver logged nothing and flips went on; it does not watch the sink.
- **Left open by the sources and not settled on the board:** where in the blank the mixer loads, where the line counter's 0 lies, what a read of a double-buffered register returns.

## H616/H618: DE33, TCON TOP, TCON TV 0, DW-HDMI 2.12a and the HDMI 2.0 TX PHY

### Blocks

The board's tree (U-Boot v2026.10's and Linux's) has **no display node**. The kernel adds the five below as nodes, with no interrupt, when the tree has `allwinner,sun50i-h616-ccu` and none of them (`THE H616'S 5 DISPLAY BLOCKS ADDED AS NODES: THE TREE NAMES NONE`, [100004-KRN-0320](../issues/100004-KRN-0320-the-zero-3s-hdmi-nodes-clocks-and-grants.md)). Addresses from Jernej Skrabec's tree. *source*, *main*, *board*.

| Block | Address | Driver uses |
|---|---|---|
| DE33 | 0x01000000, 4 MiB | 0x2A0000 |
| DW-HDMI | 0x06000000, 64 KiB, byte registers | — |
| HDMI PHY glue | 0x06010000 | 0x40 |
| TCON TOP | 0x06510000 | 0x24 |
| TCON TV 0 | 0x06515000 | 0x100 |

HPD and DDC are on dedicated pins; PI0–PI2 (HDMI's function 5) are the EMAC's on this board.

### What the firmware leaves

U-Boot has no video here. Read on 2026-11-30: syscon +0x04 = 0x01000000 (SRAM C to the CPU); PLL_VIDEO0 (CCU +0x040) 0x08006203, off; the DE's, TCON TOP's, TCON TV's, HDMI's and HDCP's clock and gate registers 0, except the DE bus gate (+0x60C) 0x00010001. The HDMI controller does not answer while its bus clock is gated. *board* (DRV-0122).

### `init`'s 14 writes

`sunxi_display/src/ccu.rs`'s `OPEN`, done by `init` as masked `NODE_UPDATE`s in this order (*main*; all 14 seen on the board, e.g. `+0x40: … -> 0xB8006202`, `+0xB1C: 0x00000000 -> 0x00030001`):

1. syscon +0x04 bit 24 → 0: SRAM C to the DE.
2. CCU +0x040 mask 0xFF03 → 0x6202: N 99, input ÷2, the output divider bit cleared.
3. +0x040 bits 31, 29, 27 set; then bit 28 (lock) awaited, up to 10 × 1 ms. PLL_VIDEO0's 4x output is 1188 MHz, its 1x **297 MHz**.
4. +0x600 → 0x81000001: the DE at PERIPH0(2X) / 2 = 600 MHz.
5. +0x60C → 0x00010001 (DE bus gate and reset).
6. +0xB5C → 0x00010001 (TCON TOP).
7. +0xB80 → 0x80000001: TCON TV 0 at 297 / 2 = **148.5 MHz**.
8. +0xB9C → 0x00010001 (TCON TV).
9. +0xB00 → 0x80000001: the TMDS clock, 148.5 MHz.
10. +0xB04 bit 31: HDMI-slow, 24 MHz, for the DDC.
11. +0xB10 → 0xC0000000: CEC from the 32 kHz oscillator (which Linux calls unusable for CEC; the controller's CEC clock is disabled anyway).
12. +0xC40 → 0x80000001: HDCP at PERIPH0 / 2 = 300 MHz.
13. +0xC4C → 0x00010001.
14. +0xB1C → 0x00030001 (HDMI bus gate and both resets).

`init` passes the TCON TV's clock as read back (`clock=`). Before a restart: the DE's bus gate off first (it reads memory), then TCON TV's, then HDMI's resets. Whether the CEC and HDCP clocks are needed at all is not settled.

### DE33

No public manual; from Linux and Jernej's series (*source*), with the bench dump after first light matching (*board*):
- the clock block at +0x8000 (resets +0, module gates +4, bus gates +8; bit 0 mixer 0 in each); CHN2CORE +0x24 = 0; **PORT02CHN +0x28 = 0x0000A980** (port 0's slots: VI0 and UI0–2 are channels 8, 9, 10);
- mixer 0's top at +0x8100 (CTL, SIZE +8, CLK +0xC); the blender at +0x281000 (background 0xFF000000, pipe 0 from slot 1);
- UI channel 0 is channel 6 at +0x1C1000: ATTR 0xFF000403 (XRGB8888, layer alpha, enabled); its scaler at +0x1C4000 written 0.
- **No double-buffer register is written on DE33** and the picture shows; that these registers take effect without a commit is a *guess*.

### TCON TOP and TCON TV 0

- TCON TOP: PORT_SEL +0x1C bits 1:0 = 2 (mixer 0 to TV0); GATE_SRC +0x20 HDMI source 1 and TV0's gate bit 20. *main*.
- TCON TV 0: GCTL bit 31 enable, **bit 1 the HDMI pad**, bit 0 IOMAP; polarity in TCON0_IO_POL +0x88, not +0xF0 (the H616's quirk, `polarity_in_ch0`); the clock delay min(v_blank − 2, 30). For 1080p60: BASIC0–5 = 0x077F0437 (×3), 0x089700BF, 0x08CA0028, 0x002B0004; IO_POL 0x03000000. *host*, *board* (the dump).
- TCON TV 0 has no divider of its own: the pixel clock is the CCU's, and a mode must be within 0.5 % of it. *source*.

### The HDMI controller, its PHY and two sequences found on the board

- `HDMI TX V2.12A (PRODUCT A0 C1, PHY TYPE F3)`. *board*.
- **The DDC:** SCL high 0xD8, low 0xFE from the 24 MHz HDMI-slow clock (about 50 kHz), one byte per operation, 10 ms bound, three tries per block. EDID byte 0 in 829 µs; base and extension in about 210 ms. *board*.
- **The HDMI pad before the DDC.** TCON TV 0's GCTL bit 1 must be set (after the TCON is stopped, its interrupts off and its pins tristated) before any DDC transfer: without it **no DDC transfer ever ends**. Release 202612022118 without it: `NO EDID: THE DDC READ OF EDID BYTE 0 DID NOT END WITHIN 10 MS` three times; bench release 202612022149 with it: the byte read. *board* (Jernej's quirk names it: "h616 has to enable pad for HDMI").
- **SVSRET before the PHY's resets.** The PHY (I2C address 0x69 behind the controller) is set up twice: power down, **set PHY_CONF0 bit 5 (SVSRET)**, MC_PHYRSTZ 1 then 0, HEACPHY_RST, a TSTCLR pulse, the PHY's registers, TXPWRON, PDDQ cleared, then up to 5 ms for the lock. **Without SVSRET the PLL never locked in 5 ms** (`NOT LIT: THE PHY'S PLL DID NOT LOCK WITHIN 5 MS`, 202612022118); **with it the lock took 204 µs** (202612022155), and 203–204 µs on every later run. *board*.
- The PHY's settings on `main` ({cpce, gmp, curr, symbol, term, vlev}): ≤27 MHz {B3, 3, 12, 8009, 7, 2B0}; ≤74.25 MHz {72, 3, 13, 8019, 4, 290}; ≤148.5 MHz {51, 3, 19, 8019, 4, 290}. *source* (Jernej's H616 tables).
- After the PHY: MC_CLKDIS 0x7C, 24 bits a pixel, no colour conversion, RGB888, a TMDS soft reset, and one FC write to clear the overflow. DVI signalling: no infoframes, no audio. *main*.
- U-Boot's `hdmi_phy_configure` returns success with the lock bit clear; Linux waits for it, and so does the driver. *source*.
- The bench dump after light: PHY_STAT0 0x03 (HPD and lock), PHY_CONF0 0x2E, GCTL 0x80000003, the line counter at +0xFC moving as on the H5. *board*, 202612022149 (not committed).

### Modes, the first screen, memory

- `MONITOR: LEN 61AE "P24h-10" (2017), EDID 1.3, HDMI, PREFERRED 2560X1440 AT 59.951 HZ, 241.500 MHZ`. The choice: CTA 1080p60 if listed, else the preferred mode, else the largest, within 0.5 % of `init`'s clock and fitting the screen's size and region; with no EDID, 1080p60. Lit: `1920X1080 AT 60.000 HZ, 148.500 MHZ (CTA-861 1080P60, LISTED), DVI`, on this monitor only. *board*, main 1ce4c4de3 and 7ffb81e37.
- **The first screen** ([100004-KRN-0321](../issues/100004-KRN-0321-the-zero-3s-first-screen-in-the-kernels-region.md)): with no screen from U-Boot and the five nodes present, the kernel takes one 1920x1080 BGR frame below 4 GiB, 64 KiB aligned, as the boot screen (`THE BOOT SCREEN IS THE KERNEL'S, 1920X1080 AT 0x40050000, FOR THE H616'S HDMI`); the compositor draws into it and `sunxi_display` scans it (`REGION 8100 KIB AT 0x40050000, THE FIRST SCREEN`). *board*, main.
- **Negative result:** before [100004-KRN-0325](../issues/100004-KRN-0325-init-knows-the-screen-by-its-shape.md), the monitor scanned the driver's own region while the compositor drew elsewhere: `init` judged "a screen" by its own frame buffer pointer, which the kernel leaves null for `init` (202612022155). The same check made the H5's driver start with `NO DEVICE` on 2026-12-03.
- **Hot plug:** on `main` 7ffb81e37 (2026-12-13) `NO MONITOR ON THE HOT-PLUG LINE`, then `A MONITOR IS PLUGGED IN` 10.5 s later, the EDID read again and the screen lit within 0.21 s; the maintainer saw the picture return. *board*, recorded on the branch `claude/100004-MOB-zero3-devices`.
- The plane's address register is 32-bit and its high part stays 0; the IOMMU is not driven, so the DE and the driver are in the memory TCB (MC-1.5). *source*.

## The 241.5 MHz question

- The P24h-10's preferred mode, 2560x1440 CVT-RB, needs 241.5 MHz. On the H5, U-Boot runs it at **240 MHz** (59.587 Hz measured), with the H3 PHY's single setting above 148.5 MHz. Several records call the H5's signal "241.5 MHz"; the register and the measurement say 240.
- Whether residual whole-picture shifts on the H5 came from that signal was asked (KRN-0313); a U-Boot limit to 148.5 MHz was built, host-tested and dropped unpushed. After the non-cacheable mapping the picture was sharp and tore only with moving content, which argues against the signal (*guess*; no record closes it).
- On the H616 the question is a PHY setting above 148.5 MHz: DRV-0148 (branch e4ee50873) adds {40, 3, 19, 8039, 5, 1AB} up to 297 MHz, **taken from Linux v6.12's H6 table**, not checked as the H616's. Its PLL for 241.5 MHz (N 161, input ÷2: 4x 1932 MHz, 1x 483 MHz, TCON ÷2) is a proposal in [100004-KRN-0373](../issues/100004-KRN-0373-the-zero-3s-first-screen-in-the-asked-mode.md), **not checked against the H616 manual**, which the repository does not hold.

## Other negative results

- QEMU has neither DE2 nor DE33, so `sunxi_display` starts with `NO DEVICE` there, and TCG has no caches to show the frame buffer's problem.
- Replacing `sunxi_display` while it runs on the H5 fails: the new copy cannot adopt its back buffer ([issues-audit/2026-12-08-h5-display-restart-audit.md](../issues-audit/2026-12-08-h5-display-restart-audit.md)); `fb=` was missing because `init`'s early read of the map lacked its right and the error was dropped ([100004-KRN-0332](../issues/100004-KRN-0332-init-reads-the-boot-screens-address-under-its-own-observe.md)).
