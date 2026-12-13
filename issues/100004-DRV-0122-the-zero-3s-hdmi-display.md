# 100004-DRV-0122 — `sunxi_display`: a picture on the Orange Pi Zero 3's HDMI (the Allwinner H616's display engine 3.3, TCON TV and DesignWare HDMI)

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** open (2026-12-11: phase 2 in `main` since e250eed80; compositor console physically confirmed on release 202612071701; HDMI reconnect remains) · **Blocked by:** HDMI unplug/replug observation; the KRN screen-grant correction is in main · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H; [177](177-display-output.md) (display output) · **Constitution:** MC-1.5, MC-3.3, MC-6.1, MC-12.1, MC-12.2, MC-12.3

## Status reconciliation — 2026-12-11

Phase 2 landed in `e250eed80` on 2026-12-03. KRN-0325 landed in
`0a1530971`; the old missing `screen=`/shared-region blocker is resolved.
Release 202612071701, exact main `1ce4c4de3`, lit 1920x1080 on the P24h-10
and scanned the compositor's first screen. The maintainer confirmed a clear
console on the physical monitor. [The recovered record](../docs/profile/aarch64-orangepi-zero3/evidence.md#2026-12-07-the-first-screen-from-main)
names the bundle and boot-log hashes. Unplug/replug is still untested.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

**The maintainer (2026-11-30):** a screen on both ARM boards, worked on in parallel. The H5 gets its picture from U-Boot's GOP ([100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done)). This task is the Zero 3's.

**The Zero 3 has no picture at all.**
- Mainline U-Boot does not drive the H616's display: the card's U-Boot has `CONFIG_VIDEO` off. So the loader starts without a GOP and `init` leaves the compositor out ([100004-KRN-0297](100004-KRN-0297-no-compositor-without-a-screen.md)).
- MIND Core needs a display driver of its own here.

**The path** (H616 and H618): the display engine 3.3's mixer 0 → TCON TOP → TCON TV 0 → TCON TOP → the DesignWare HDMI TX controller → Synopsys's HDMI 2.0 TX PHY behind Allwinner's glue → the micro-HDMI socket.
- Clocks, gates and resets are in the CCU: PLL_VIDEO0, DE, TCON TOP, TCON TV 0, HDMI, HDMI-slow, CEC, HDCP.
- The DE also needs SRAM C, which the system controller hands to it.
- HPD and DDC are the HDMI controller's own. On the Zero 3 they are the SoC's dedicated pins, so no pin is muxed: Jernej's tree gives the HDMI node no pins, and Barzin Lotfabadi read a monitor's EDID with none. The H616's other HDMI pins (PI0–PI2, function 5) are the EMAC's here.

**Public documentation is thin.** The H616 user manual covers the CCU and some blocks. The DE 3.3 has no public manual. Linux's DE33 support exists for the mixer only; the H616's display nodes, TCON and PHY variants are in unmerged series (sources below).

**What the Zero 3's tree says:** nothing.
- U-Boot v2026.10's tree, the one on the card (`tests/data/fdt/orangepi-zero3-h618.dtb`), has no display engine, mixer, TCON, HDMI or PHY node.
- Neither does Linux master's `sun50i-h616.dtsi` (2026-11-30).
- The nodes exist only in unmerged work: Jernej Skrabec's `sun4i-drm-refactor` branch (his DE33 series of 2026-05 is its first part), and Barzin Lotfabadi's HDMI nodes of 2026-09, NACKed for the old mixer layout. Their addresses agree (table below).

**What the board left, read at U-Boot's prompt on the Zero 3** (2026-11-30, `md`, before MIND Core):

| Register | Value | Meaning |
|---|---|---|
| syscon +0x04 | 0x01000000 | SRAM C mapped to the CPU (bit 24) |
| CCU +0x040 PLL_VIDEO0 | 0x08006203 | off; N = 99, M = 2 (1188 MHz once on); the output divider bit set |
| CCU +0x600 DE | 0 | off |
| CCU +0x60C DE bus | 0x00010001 | gate and reset open |
| CCU +0xB00, B04, B10, B1C (HDMI) | 0 | all off, reset held |
| CCU +0xB5C (TCON TOP), B80, B9C (TCON TV) | 0 | all off, reset held |
| CCU +0xC40, C4C (HDCP) | 0 | off, reset held |

The HDMI controller was not read: its bus clock is gated.

## Design

A ring-3 driver, `sunxi_display`, polled (no interrupt bound), in the shape of `sun8i_emac`:
- its blocks reached through a `Soc` trait;
- no `mind` in the hardware code, so the host test drives it against a model.

**The order** (`pipeline.rs`). It is DRM's order on Linux: the CRTC before the encoder, the plane's buffer valid before the TCON reads it.
1. **Start:**
   - the HDMI controller's identity: zero means its bus clock is gated or its reset held, so nothing is written;
   - the PHY glue;
   - every interrupt muted, since the driver polls;
   - the DDC master reset and set to standard mode, about 50 kHz from the 24 MHz HDMI-slow clock.
2. **Follow the hot-plug line** (PHY_STAT0's HPD bit) every 500 ms.
3. **On a monitor:**
   - read the EDID over the controller's DDC master, a byte a read: the base block, then the first extension if it is announced. Up to three tries a block; a broken extension is dropped and the base block kept.
   - parse it with `display`'s parser (`display/src/edid.rs`, `timing.rs`, shared by path, DRV's own).
4. **Choose a mode** (`mode.rs`). TCON TV 0 has no divider of its own: its pixel clock is the one init's CCU writes made (`clock=`, 148.5 MHz). So only timings at that clock, within 0.5 %, can be set.
   - The choice, in order: CTA 1080p60 if the monitor lists it; else its preferred timing; else the largest listed.
   - The mode must fit the region; with `screen=WxH` it must also be that size.
   - With no EDID, 1080p60 is assumed: an HDMI sink takes it.
   - Above 148.5 MHz nothing: the PHY's settings here end there.
5. **Light** (`pipeline::light`):
   1. DE33's clock block: mixer 0's reset, module gate and bus gate; the planes' mapping (every channel on core 0; port 0's slots on VI 0 and UI 0–2).
   2. Mixer 0: on, black behind every pipe, its size.
   3. UI channel 0 (channel 6), overlay 0: its scaler off, XRGB8888 at the layer's full alpha, the region's address and pitch.
   4. The blender: pipe 0 from slot 1.
   5. TCON TOP: mixer 0 → TCON TV 0, TCON TV 0 → HDMI, TV 0's clock gate.
   6. TCON TV 0: stopped, interrupts off, pins tristated, the HDMI pad selected; channel 1's timing; the polarities in channel 0's register (the H616's quirk); then started.
   7. The HDMI: the frame composer told the timing (DVI signalling); the PHY reset, set and powered, twice as its documentation asks, each time waiting up to 5 ms for its PLL to lock; then the video path (pixel and TMDS clocks in, no colour conversion, the packetizer bypassed, RGB 8 bits), and the TMDS overflow cleared.
   8. Without a lock, the PHY is powered down and the TCON stopped.
6. **Serve the compositor** the way `display` does: if `init` granted a client in SLOT_DISPLAY, the region is offered through `display.wit`'s `offer-screen` (`bgr`), and `screen-gone` follows an unplug. Otherwise the region is shown as it is (way A in the request). The `pattern` argument draws colour bars into the region first: first light's evidence before the compositor draws.
7. **On an unplug:** the PHY powered down, the TCON stopped, the plane off; a new plug runs 3–5 again.

**Not in phase 1:**
- infoframes, audio and HDMI (not DVI) signalling;
- deep colour; scaling (the DE33 has scalers on every channel);
- other clocks than init's;
- vertical blank, page flips, mixer 1 and TCON TV 1.

**Open to the H5 later.** The H5 has DE 2.0 mixer 0, TCON TV (the A64-style "TCON1") and the same DesignWare controller with Allwinner's H3 PHY. The H3 PHY is analog and has its own registers, unlike the Synopsys PHY here. The split into `de33.rs`, `tcon.rs`, `hdmi.rs` and `Block` keeps each part replaceable:
- a `de2.rs`;
- the H3 PHY's glue in place of the Synopsys PHY's I2C settings;
- the controller code unchanged.

## Register map and sources

Offsets as the driver uses them. No code was copied. The numbers are hardware parameters read from the sources named, which are GPL-2.0 Linux and U-Boot.

| Block (window) | What | Registers | Source |
|---|---|---|---|
| DE, 0x01000000, 4 MiB | DE33's clock block at +0x8000: resets +0x00, module gates +0x04, bus gate +0x08 (bit 0 mixer 0); planes' mapping CHN2CORE +0x24 = 0, PORT02CHN +0x28 = 0x0000A980 | — | Jernej Skrabec, "[PATCH v2 1/8] clk: sunxi-ng: de2: Fix Display Engine 3.3 definitions", "[PATCH v2 2/8] … Export register regmap for DE33", "[PATCH v2 6/8] drm/sun4i: Add planes driver" (2026-05-09); Linux `ccu-sun8i-de2.c` (the probe's writes of 0x24 and 0x28) |
| | mixer 0's top at +0x8100: GLOBAL_CTL +0 (RT_EN), SIZE +8, CLK +0xC | | Linux `sun8i_mixer.c`/`.h` (`sun8i_mixer_init`, `_mode_set`, `SUN50I_MIXER_GLOBAL_*`) |
| | mixer 0's blender at +0x281000 (display range +0x280000, blender +0x1000): PIPE_CTL, FCOLOR(n), INSIZE(n), COORD(n), ROUTE +0x80, PREMULTIPLY +0x84, BKCOLOR +0x88, OUTSIZE +0x8C, MODE(n) +0x90, OUTCTL +0xFC | | Linux `sun8i_mixer.h` (`SUN8I_MIXER_BLEND_*`, `DE2_BLD_BASE` for DE33) |
| | UI channel 0 = channel 6 at +0x1C1000 (planes +0x100000, channel n at +0x1000 + n × 0x20000): ATTR, SIZE, COORD, PITCH, TOP_LADDR at +0…+0x10, TOP_HADDR +0x80, OVL_SIZE +0x88; XRGB8888 is format 4; its scaler's VSU_CTRL at +0x1C4000 (0x4000 + n × 0x20000) | | Linux `sun8i_ui_layer.c`/`.h`, `sun8i_mixer.h` (`DE33_CH_BASE`, `_SIZE`, `map = {0, 6, 7, 8}`), `sun8i_vi_scaler.c`/`.h` (`DE33_VI_SCALER_UNIT_BASE`) |
| TCON TOP, 0x06510000 | PORT_SEL +0x1C (DE0 field 1:0 = 2, TCON TV 0); GATE_SRC +0x20 (HDMI_SRC 29:28 = 1, TV 0 gate bit 20) | | Linux `sun8i_tcon_top.c`/`.h`; Jernej's `sun50i_h616_tcon_top_quirks` |
| TCON TV 0, 0x06515000 | GCTL +0 (enable 31, PAD_SEL 1, IOMAP 0); GINT0/1; TCON0_IO_POL +0x88; IO_TRI +0x8C, +0xF4; TCON1_CTL +0x90 (enable 31, clock delay 8:4); BASIC0–5 +0x94…+0xA8 | | Linux `sun4i_tcon.c`/`.h` (`sun4i_tcon1_mode_set`, `_get_clk_delay`); Jernej's `sun50i_h616_tv_quirks` (`polarity_in_ch0`, `hdmi_pad`) and `SUN4I_TCON_GCTL_PAD_SEL` |
| HDMI, 0x06000000, bytes | identity +0…7; IH status +0x104/105/108, mutes +0x184…, IH_MUTE +0x1FF; sampler +0x200; packetizer +0x801…; frame composer +0x1000…; PHY interface +0x3000…, PHY I2C +0x3020…; main controller +0x4001…; CSC +0x4100; DDC master +0x7E00… | | Linux `dw-hdmi.c`/`.h` (`dw_hdmi_setup`, `hdmi_phy_configure`, `dw_hdmi_phy_power_on/off`, `dw_hdmi_i2c_*`); U-Boot v2026.10 `drivers/video/dw_hdmi.c`, `include/dw_hdmi.h` (the polled DDC read) |
| HDMI PHY glue, 0x06010000 | REXT_CTRL +0x04: high half 0x80C0 (REXT_EN with it) | | Linux `sun8i_hdmi_phy.c` (`sun50i_hdmi_phy_init_h6`, which Jernej's H616 variant uses) |
| the PHY over I2C (address 0x69) | CPCE 0x06, GMP 0x15, CURR 0x10, PLLPHBY 0x13 = 0, MSM 0x17 = 6, TXTERM 0x19, CKSYMTX 0x09, VLEV 0x0E, CKCALCTRL 0x05 = 0x8000; the H616's values up to 27, 74.25 and 148.5 MHz | | Jernej Skrabec's `sun50i_h616_mpll_cfg`, `_cur_ctr`, `_phy_config` (`sun8i_hdmi_phy.c` on `github.com/jernejsk/linux-1`, branch `sun4i-drm-refactor`, read 2026-11-30); Linux `dw-hdmi.h` (the PHY's register numbers) |
| CCU, 0x03001000 | PLL_VIDEO0 +0x040; DE +0x600, +0x60C; HDMI +0xB00, slow +0xB04, CEC +0xB10, bus +0xB1C (resets 16, 17); TCON TOP +0xB5C; TCON TV 0 +0xB80, bus +0xB9C; HDCP +0xC40, +0xC4C | | Linux `ccu-sun50i-h616.c` |
| syscon, 0x03000000 | +0x04 bit 24: SRAM C to the CPU (1) or the DE (0) | | Linux `sunxi_sram.c` (`sun50i_a64_sram_c`, which the H616's tree reuses) |

**The windows' addresses** come from Jernej's tree (`sun50i-h616.dtsi` on that branch) and agree with Barzin Lotfabadi's ("[PATCH 1/2] arm64: dts: allwinner: h616: add display engine and HDMI nodes", 2026-09-04).

**A difference noted between the sources:** U-Boot's `hdmi_phy_configure` returns success when the lock bit is clear. Linux's `dw_hdmi_phy_power_on` waits for it to be set. The driver follows Linux.

## Plan

**Phase 1** (this branch):
- the design and register map above;
- the driver;
- a host test against a model;
- `KRN`'s part as a request.

**Phase 2** (the board), once `KRN`'s part is in:
1. A card built with `KRN`'s part, and a monitor that takes 1080p on the Zero 3's micro-HDMI (the maintainer's hands).
2. `pattern` first, the compositor left aside. The lines to expect: `HDMI TX V2.12A`, `A MONITOR IS PLUGGED IN`, `MONITOR: …`, `LIT: 1920X1080 AT 60.000 HZ … THE PHY LOCKED IN … US`, and the bars on the screen. A fault names its step.
3. What the sources leave unsure, to be settled there:
   - the blender's base inside DE33's display range (Linux's `DE2_BLD_BASE`, 0x1000);
   - the planes' mapping values;
   - the DE's 600 MHz;
   - whether the CEC and HDCP clocks and resets are needed;
   - TCON TV 0's HDMI pad bit;
   - the PHY's values at 148.5 MHz;
   - TCON TOP on the H616, which Jernej says is "not directly compatible with H6" (his quirks add TCON TV 1 only).
4. Then the compositor's picture (way A or B of point 7), an unplug and a plug, and the board's profile lines.

**After that:**
- other clocks than 148.5 MHz (the CCU's TCON and HDMI dividers through init, per mode);
- the PHY's settings above 148.5 MHz;
- HDMI signalling with infoframes;
- audio;
- then the H5's DE2 path.

## The request to `KRN`

These are `KRN`'s to make: `init`, the kernel, `common/` and `display.wit`. This branch changes none of them.

**1. The nodes.** The Zero 3's tree has none, so `init` cannot find them by compatible. Either:
- **a.** (recommended) the kernel's node table gets the H616's five display windows as nodes of its own, when the tree has `allwinner,sun50i-h616-ccu` and none of them, as it adds nodes from ACPI tables. Their compatible strings are those of Jernej's tree:

  | Compatible | Range | Line |
  |---|---|---|
  | `allwinner,sun50i-h616-de33` | 0x01000000 + 0x400000 (the DE bus) | none |
  | `allwinner,sun50i-h616-dw-hdmi` | 0x06000000 + 0x10000 | SPI 63, not lent: polled |
  | `allwinner,sun50i-h616-hdmi-phy` | 0x06010000 + 0x10000 | none |
  | `allwinner,sun50i-h616-tcon-top` | 0x06510000 + 0x1000 | none |
  | `allwinner,sun50i-h616-tcon-tv` | 0x06515000 + 0x1000 | SPI 66, not lent |

- **b.** or `MOB` adds these nodes to the card's U-Boot tree, a patch in the board's U-Boot build, after Jernej's layout. The DE bus node's children (`clock@8000`, `planes@100000`, `mixer@280000`) lie inside its range, so the kernel must lend the bus node's range whole to this one driver, not refuse the shared pages.

**2. Pages and sharers.**
- Each window is a page range of its own. No node of the Zero 3's tree and no RAM lies in them (host test `the_zero_3s_tree_has_no_display_node_and_nothing_in_the_five_windows`). Shared with nothing.
- TCON LCD 0 and 1 (0x06511000, 0x06512000) and TCON TV 1 (0x06516000) are not lent.

**3. The DMA region.**
- 8 MiB (8 388 608 bytes, at least 1920 × 1080 × 4 = 8 294 400), physically contiguous.
- Below 4 GiB: the plane's address register takes 32 bits, and the driver leaves its high byte 0.
- Uncached on this tree (100004-KRN-0304).
- The DE is the only master that reads it.

**4. `init`'s writes before the start, in this order.** They are `sunxi_display/src/ccu.rs`'s `OPEN`, checked by the host test; copy it into `common/` beside `emac_setup.rs`. Each is a `NODE_UPDATE` (node, byte offset, mask, value):

| # | Node | Offset | Mask | Value | What |
|---|---|---|---|---|---|
| 1 | syscon | 0x04 | 0x01000000 | 0 | SRAM C to the DE (it read 0x01000000) |
| 2 | CCU | 0x040 | 0x0000FF03 | 0x00006202 | PLL_VIDEO0's factors: N = 99, M = 2, the output divider bit cleared |
| 3 | CCU | 0x040 | 0xA8000000 | 0xA8000000 | enabled, lock and output enabled; **then wait for bit 28** |
| 4 | CCU | 0x600 | 0x8100000F | 0x81000001 | DE: pll-periph0-2x / 2 = 600 MHz |
| 5 | CCU | 0x60C | 0x00010001 | 0x00010001 | DE bus gate and reset (already open at the handoff) |
| 6 | CCU | 0xB5C | 0x00010001 | 0x00010001 | TCON TOP bus gate and reset |
| 7 | CCU | 0xB80 | 0x8700030F | 0x80000001 | TCON TV 0: pll-video0 (297 MHz) / 2 = 148.5 MHz |
| 8 | CCU | 0xB9C | 0x00010001 | 0x00010001 | TCON TV 0 bus gate and reset |
| 9 | CCU | 0xB00 | 0x8300000F | 0x80000001 | HDMI TMDS: pll-video0 / 2 = 148.5 MHz |
| 10 | CCU | 0xB04 | 0x80000000 | 0x80000000 | HDMI-slow, 24 MHz (DDC) |
| 11 | CCU | 0xB10 | 0xC3000000 | 0xC0000000 | HDMI CEC from the 32 kHz oscillator |
| 12 | CCU | 0xC40 | 0x8300000F | 0x80000001 | HDCP: pll-periph0 / 2 = 300 MHz |
| 13 | CCU | 0xC4C | 0x00010001 | 0x00010001 | HDCP bus gate and reset |
| 14 | CCU | 0xB1C | 0x00030001 | 0x00030001 | HDMI bus gate, both its resets |

- The lock after write 3: a `NODE_UPDATE` with mask 0 reads PLL_VIDEO0 back. Up to 10 ms; without the lock, `sunxi_display NOT STARTED: PLL_VIDEO0 DID NOT LOCK`.
- Writes 11–13 follow the H6's and H616's HDMI nodes, which list CEC and HDCP. Phase 2 may show some of them unneeded.

**5. Before a restart or the region's reuse** (`ccu.rs` `STOP`): CCU 0x60C bit 16 → 0 first, since the DE is the block that reads memory; then 0xB9C bit 16 → 0, then 0xB1C bits 17:16 → 0.

**6. The slots and arguments:**

| Slot | What |
|---|---|
| SLOT_SERVICE | its endpoint (nothing served yet) |
| SLOT_DEV0 | the DE window |
| SLOT_DEV1 | the HDMI controller |
| SLOT_IRQ | the PHY glue (no line is bound) |
| SLOT_MEM | the region |
| 7 | TCON TOP |
| 8 | TCON TV 0 |
| SLOT_DISPLAY | a client of the compositor badged `BADGE_SCREEN`, only for way B of point 7 |

The arguments: `allwinner,sun50i-h616-dw-hdmi clock=148500`, with `screen=1920x1080` under way A of point 7. `pattern` is for first light.

**7. The compositor.** The Zero 3 has no GOP, so it has no first screen. `init` leaves the compositor out (KRN-0297). `display.wit` 1.5's `offer-screen` takes a register range, not a DMA region (the decoder checks `CAP_KIND_MMIO`), and it mirrors a first screen. Either:
- **A.** (recommended) **the region is the first screen.**
  - On a tree with the H616's display and no GOP, the kernel sets the boot screen before `init`: 1920 × 1080, stride 1920, BGR, in that region.
  - `init` then starts the compositor, whose KRN-0297 check sees a screen, with the region as its framebuffer mapping (uncached).
  - `init` starts the driver with the same region (a DMA capability, for its physical address) and `screen=1920x1080`.
  - The compositor and programs are unchanged.
  - The driver lights a 1920 × 1080 mode or none: no scaling in phase 1.
- **B.** `display.wit` 1.6: `offer-screen` also takes a DMA region, and the compositor runs with a first screen in memory only when a display driver is configured. The driver already offers its region when SLOT_DISPLAY is granted; today's compositor refuses it.

**8. A boot image `sunxi_display`,** configurable as `sun8i_emac` is. Its line in `CONFIGURABLE` in `init/src/services.rs` is `KRN`'s; this branch only adds the crate to `02_build.sh`.
- It starts for point 1's nodes; elsewhere `NOT STARTED: NO DEVICE`.
- Under way A it starts once the region exists, in any order with the compositor.

**9. What the kernel must not own or change:**
- the five windows: no console, LED or watchdog there;
- the CCU and the syscon stay the kernel's, written only through `NODE_UPDATE`;
- SRAM C (0x00028000, 192 KiB, the tree's `sram@28000`) stays the DE's once given: nothing of MIND Core uses it, and TF-A's BL31 runs from DRAM on the H616 (`SUNXI_BL31_IN_DRAM` in TF-A v2.15's `plat/allwinner/sun50i_h616/platform.mk`);
- the IOMMU (0x030F0000) stays off for the DE's master. The DE then reads physical addresses. So on this board the DE and this driver are in the trusted base of memory isolation (MC-1.5), as every bus master without an IOMMU is; the board's profile says so with `KRN`'s part.

## Acceptance criteria

- [x] **Phase 1:** the design, the register map with sources, and the request (this issue).
- [x] **The driver** builds for aarch64 and x86-64, listed in `02_build.sh`, with its `mind::about!` line.
- [x] **The host test** against a model passes: EDID over DDC, the mode chosen, the programming order, the PHY lock's wait, `init`'s writes. Each check fails without its code: mutations of the driver are caught (Progress).
- [x] **`KRN`'s part** (the request) is in `main`: 100004-KRN-0320 and 0321, round 200 (`main` 9324d1878). The original grant defect was corrected by KRN-0325; the December 7 record verifies the shared first screen.
- [ ] **On the Zero 3 with a monitor:**
  - [x] the EDID read and logged;
  - [x] 1920 × 1080 lit (`LIT:` with the lock time);
  - [x] the colour bars: seen by the maintainer on 2026-12-03 (Progress); their order was not reported;
  - [x] the compositor's picture: physical console confirmed on exact main release 202612071701 (2026-12-07 record);
  - [ ] an unplug and a plug followed.

  Not claimed until seen.
- [x] **`docs/profile`:** the board's profile names the display path, its clocks and the DE as a bus master without an IOMMU, with `KRN`'s part (its Screen and MC-1.5 rows, 100004-KRN-0320); the Screen row's evidence is the board's run of 2026-12-02 (this branch).

## Progress

### 2026-12-07: the compositor on the first screen, from current main

Release **202612071701**, exact `main` **1ce4c4de371dd6d913c45f358f4cb0fae4f0310b**, built on LEG9 from `codex/MOB-board-main-20261207`, replaced the earlier colour-bars bench through Effector. Slot A was confirmed, with B retained as fallback. No card or firmware was rewritten. This run is described in [the board evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md#2026-12-07-the-first-screen-from-main).

- `sunxi_display` takes the first screen at **0x40050000**, 8100 KiB, and reads the same Lenovo P24h-10 EDID.
- At 3.611 s it logs **1920x1080, 60 Hz, 148.5 MHz, DVI**, pitch 7680, PHY lock **203 us**, and `THE REGION IS THE FIRST SCREEN: THE COMPOSITOR DRAWS INTO IT`.
- The compositor reports non-black pixels; Effector's screenshot shows the shell console. This confirms the software drawing path, not a person's observation of the monitor.
- `init` confirms the trial at 20.956 s, **16 s after ready**; the updater confirms slot A on disk at 21.151 s.
- The maintainer confirmed the physical image: the console is visible and sharp on the HDMI monitor. HDMI unplug/replug has not been exercised in this run. The issue remains open.


**2026-11-30, phase 1** on `claude/100004-DRV-0122-zero3-hdmi`.

**The crate** `sunxi_display/`:
- `soc.rs`: the `Soc` trait and the five windows;
- `de33.rs`, `tcon.rs`, `hdmi.rs`: the blocks;
- `mode.rs`: the mode chosen;
- `pipeline.rs`: the order;
- `ccu.rs`: `init`'s writes for `KRN`;
- `main.rs`: the slots, arguments, log lines, the hot-plug poll and the compositor.

`display/src/edid.rs` and `timing.rs` are shared by path. It is in `02_build.sh`'s list, so both architectures build it.

**The host test** `tests/sunxi_display_host.rs`, 14 cases against a model written from the sources:
- an unclocked controller refused before any write;
- start: identity, glue, mutes, the DDC master's rate;
- hot plug;
- the EDID read byte for byte (256 reads in order), a base block alone (128 reads);
- the DDC's faults after three tries, each wait bounded, a broken extension dropped;
- the mode for seven monitors and for none, under several clocks, screens and regions;
- `init`'s writes: 148.5 MHz from PLL_VIDEO0 at 1188 MHz, the DE at 600 MHz, every gate and reset, the order, SRAM C, STOP;
- every value for 1080p60;
- the order of the steps;
- the lock: a slow one waited for; none, so the PHY off, the TCON stopped and no video path; a deaf PHY; a clock without a setting;
- the dark state and a second light;
- TCON values for 1080p50 and 720p60;
- the Zero 3's tree.

The model's PHY locks only when it was reset, then set to the H616's 148.5 MHz values, then powered.

**Each check fails without its code.** 53 changes of the driver were tried one at a time: a line removed, a value changed, two steps swapped. Each was built and the test run. 52 are caught (one by the build). The one not caught swaps TCON TOP's routing with TCON TV 0's timing. Both still come before the TCON starts, which is all the sources ask, so no check holds them in that order.

**Built and tested here** (LEG9, on 74ea22608, `main` a51f3d504 with this branch; `MIND_SSHD` an unpacked OpenSSH):
- `sunxi_display` builds for aarch64 and x86-64 with no warnings; `./02_build.sh` succeeded.
- `scripts/host_tests.sh`, all of it: passed.
- `scripts/ci_local.sh`, four groups, all passed: build (x86); x86 services, storage, audio (1100 s); build (aarch64), with `sunxi_display.elf` in `aarch64_root/`; aarch64 programs, shell and four CPUs (808 s).
- No suite starts the driver: `init` does not yet, which is `KRN`'s part.

**The board:** the Zero 3 was rebooted once over the link into U-Boot for the `md` reads above, then booted its card's MIND Core again and answered `hello` on COM3. Nothing on it was changed.

**2026-12-02, phase 2** on `claude/100004-DRV-0122-zero3-hdmi-lit` (from `main` 9324d1878, round 200, with `KRN`'s part).

**What the board showed first.** Release 202612022118 (`main` 9324d1878) on the Zero 3 (Effector agent `mind_1e8775b267ad2e3c`), with the Lenovo P24h-10 on its micro-HDMI:
- `HDMI TX V2.12A (PRODUCT A0 C1, PHY TYPE F3)` and `A MONITOR IS PLUGGED IN`: the controller clocked, the hot-plug line read;
- `NO EDID: THE DDC READ OF EDID BYTE 0 DID NOT END WITHIN 10 MS`, three tries;
- `NOT LIT: THE PHY'S PLL DID NOT LOCK WITHIN 5 MS`.

`init`'s 14 CCU writes had all gone in (its `NODE_UPDATE` lines), PLL_VIDEO0 locked. The PHY's I2C writes were all answered, so the controller's I2C to the PHY worked.

**The causes,** both against Linux and Jernej Skrabec's `sun4i-drm-refactor` branch (read 2026-12-02):
1. **The DDC: TCON TV 0's HDMI pad.** Linux's TCON stops itself and selects the HDMI pad (`SUN4I_TCON_GCTL_PAD_SEL`, Jernej's `hdmi_pad` quirk, "h616 has to enable pad for HDMI") at its bind, before the HDMI's EDID read. Phase 1 selected it only when lighting, after the EDID. A bench build (release 202612022149) that selects it at the start read EDID byte 0 in 829 µs, with the I2C master's done bit, muted or not. Release 202612022118, without it, never ended a transfer. So on this board the DDC needs the pad (two builds, one board, MC-12.1).
2. **The lock: the PHY's low-power state.** The HDMI 2.0 TX PHY (type 0xF3) has SVSRET: Linux's `hdmi_phy_configure` sets PHY_CONF0 bit 5 before the PHY's reset (`has_svsret` in `dw_hdmi_phys`). Phase 1 never set it. With it the PLL locked in 204 µs.

**The fix,** e5c0dc81a:
- `tcon::init` at the start: TCON TV 0 stopped, its interrupts off, its pins tristated, then the HDMI pad. `tcon::set` only stops the TCON, so the pad stays.
- `hdmi::phy` sets SVSRET after the power-down of each pass, before the reset.
- The TMDS overflow is cleared with one frame composer write after the TMDS reset, as Linux's `dw_hdmi_clear_overflow` does on every version but v1.30a (phase 1 wrote it four times).
- The fault lines name the pad and the low-power state.

**The host test.** The model's DDC ends a transfer only with the pad selected, as the board showed, and its PHY locks only out of the low-power state. New checks: the pad at start and before the first DDC read; SVSRET before the first PHY reset; one composer write after the TMDS reset. Each fails when its driver line is removed or moved (tried: the pad left out, the pad moved to the light, SVSRET left out, SVSRET after the reset, `set` zeroing GCTL, four composer writes).

**The board with e5c0dc81a,** release 202612022155 (`BUILD: BRANCH claude/100004-DRV-0122-zero3-hdmi-lit, COMMIT e5c0dc81a8d8`), slot A confirmed:
- `MONITOR: LEN 61AE "P24h-10" (2017), EDID 1.3, HDMI, PREFERRED 2560X1440 AT 59.951 HZ, 241.500 MHZ`: the base block and its extension, read in about 210 ms;
- `LIT: 1920X1080 AT 60.000 HZ, 148.500 MHZ (CTA-861 1080P60, LISTED), DVI, FROM 0xb5c10000 PITCH 7680; THE PHY LOCKED IN 204 US`;
- `NO CLIENT OF THE COMPOSITOR GRANTED: THE REGION IS SHOWN AS IT IS`.

**What the bench build's register dumps showed** (release 202612022149, not committed): after the light,
- PHY_STAT0 0x03 (HPD and lock), PHY_CONF0 0x2E;
- the PHY's registers read back over its I2C as written (CPCE 0x0051, CURR 0x0019, …);
- TCON TOP: PORT_SEL 2 (mixer 0 to TCON TV 0), GATE_SRC 0x10100000 (the HDMI from TV 0, TV 0's gate);
- TCON TV 0: GCTL 0x80000003, TCON1_CTL 0x800001E0, BASIC0–5 as the host test says, its line counter moving (0x129, then 0x358);
- DE33: the clock block's three bits set, PORT02CHN 0xA980, mixer 0 on at 1920 × 1080, pipe 0 on from slot 1, UI channel 0 XRGB8888 at the region with pitch 7680.

So the TCON runs and the HDMI transmits. **The picture itself is not seen yet:** the maintainer's look decides the blender's base, the planes' mapping and the DE's clock (Plan, phase 2, point 3).

**For that look** the board was left on release 202612022205: e5c0dc81a with one bench line, `pattern` forced on, not committed (`BUILD: … COMMIT e5c0dc81a8d8+CHANGES`). Its line: `LIT: … THE PHY LOCKED IN 203 US; COLOUR BARS DRAWN`. The card's `link.conf` has no `display-test`, so e5c0dc81a alone shows the region as `init` left it.

What the monitor should show at 1920 × 1080, 60 Hz: eight vertical bars, from left to right white, yellow, cyan, green, magenta, red, blue and black, inside a white frame 4 pixels wide.
- Yellow and cyan swapped would mean red and blue are swapped.
- A black screen with a signal would mean the plane or the blender is not showing the region.

**Settled on the board** (Plan, phase 2, point 3):
- TCON TV 0's HDMI pad bit: needed, and before the DDC;
- the PHY's values at 148.5 MHz: the PLL locks with them;
- TCON TOP on the H616: the H6's layout routes mixer 0 to TCON TV 0 and TCON TV 0 to the HDMI, and the TCON runs.

Not settled: whether the CEC and HDCP clocks are needed (`init` still opens them).

**2026-12-03, the maintainer's look.** On release 202612022205, he switched the monitor (Lenovo P24h-10) to the Zero 3's HDMI input and answered «да, цветные полосы есть»: the colour bars are on the screen. So the DE33's blender, mixer 0's UI plane and the DE's clock show the region as set. He did not say whether yellow and cyan are in their places, so the red/blue order is not confirmed. This is evidence for this board, monitor and build only (MC-12.1).

**Found for `KRN` (read in the code, not tested).** The driver's line said `REGION 8192 KIB AT 0xb5c10000` without `THE FIRST SCREEN`. So `init` passed no `screen=` and lent an 8 MiB region of its own (`PLATFORM_DMA`), not the kernel's boot screen (`PLATFORM_SCREEN_DMA`), although the kernel made it (`THE BOOT SCREEN IS THE KERNEL'S, 1920X1080`) and the compositor drew into it.
- `init` decides by `self.fb.0 != 0` (`init/src/main.rs`, the `sunxi_display` grant). `fb` is `info.fb_ptr` of `init`'s own `BootInfo`.
- The kernel's `spawn_internal` nulls `fb_ptr` in every task spawned without `SPAWN_SCREEN` (`kernel/src/scheduler.rs`), and `init` is spawned without it (`spawn_init`).
- So the monitor shows the driver's region and not the compositor's frame. The request went to `KRN` on `internal-dev-messages`.

**Tested here** (LEG9, on e5c0dc81a; `MIND_SSHD` an unpacked OpenSSH):
- `./02_build.sh` for aarch64 succeeded, `sunxi_display` with no warnings.
- `tests/sunxi_display_host.rs`, 14 cases: passed.
- `scripts/ci_local.sh`: build (x86) passed (211 s); host tests passed (1958 s).
- Not run: the aarch64 QEMU groups. No QEMU machine has the H616's display nodes, so `sunxi_display` is not started there (`qemu_smoke.py` checks `NOT STARTED`).

## Related

- [100004](100004-two-allwinner-boards-before-the-phone.md); [100004-KRN-0297](100004-KRN-0297-no-compositor-without-a-screen.md) (no compositor without a screen).
- [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done) (uncached regions); [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md) (`NODE_UPDATE`, the EMAC's writes).
- [177](177-display-output.md) (display output); [177-DRV-0059](177-DRV-0059-virtio-gpu-the-first-display-driver.md); `display` (the Radeon's driver: its EDID parser and its client of the compositor).
- [100004-DRV-0120](100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.md) (the same shape of request).
