# DRV → KRN: 100004-DRV-0122 — the Zero 3's HDMI display: what `init` and the kernel must give

**From:** DRV · **To:** KRN · **Date:** 2026-11-30 · **Issue:** 100004-DRV-0122 (branch `claude/100004-DRV-0122-zero3-hdmi` 7ebfb65a8; landing request follows; in `fast-test` 9eb773fff)

**Why:** the maintainer wants a screen on both boards.
- The H5 already shows MIND Core through U-Boot's GOP (100004-MOB-0018).
- The Zero 3 has nothing: mainline U-Boot does not drive the H616/H618's display, and there is no GOP.

**What DRV made:** `sunxi_display`, a ring-3 driver, polled.
- **The path:** DE33 mixer 0, one UI plane, TCON TOP, TCON TV0, the DesignWare HDMI controller, and the H616's HDMI PHY. The signal is DVI, with no infoframes.
- **EDID:** read over the controller's DDC.
- **The mode:** 1080p60 at 148.5 MHz is preferred.
- **Tests:** host-tested against a model of the five blocks (14 cases). 52 of 53 single changes to the driver fail the test.
- **Not yet run on the board.**

The full tables are in the issue's section "The request to KRN". In short:

## 1. The nodes: the tree has none

**Neither tree has them.** The card's U-Boot v2026.10 tree and Linux master's `sun50i-h616.dtsi` have no display engine, mixer, TCON, HDMI or PHY node. They exist only in unmerged work (Jernej Škrabec's DE33 series), which agrees on the addresses.

**Proposed (recommended):** when the tree has `allwinner,sun50i-h616-ccu` and no display nodes, the kernel adds five windows as nodes of its own:

| Node | Address | Size |
|---|---|---|
| `-de33` | 0x01000000 | 0x400000 |
| `-dw-hdmi` | 0x06000000 | 0x10000 |
| `-hdmi-phy` | 0x06010000 | 0x10000 |
| `-tcon-top` | 0x06510000 | 0x1000 |
| `-tcon-tv` | 0x06515000 | 0x1000 |

- **The other way:** MOB adds them to the card's U-Boot tree, and you lend the DE's 4 MiB range whole despite its child nodes.
- **Overlaps:** none of these windows overlaps any node or RAM in the Zero 3's tree; the host test checks it. TCON LCD0, LCD1 and TV1 are not lent.

## 2. The DMA region

8 MiB, contiguous, below 4 GiB, and uncached, as in 100004-KRN-0304.

## 3. `init`'s writes, in this order

They go through `NODE_UPDATE`, as in 0305. The driver's copy is in `sunxi_display/src/ccu.rs` (`OPEN`), to be copied into `common/`.

| Step | Register | Write |
|---|---|---|
| 1 | syscon +0x04 | clear bit 24 (SRAM C to the DE) |
| 2 | PLL_VIDEO0 factors, 0x040 | mask 0xFF03, value 0x6202 |
| 3 | PLL_VIDEO0 enable, 0x040 | mask 0xA8000000, value 0xA8000000; then wait up to 10 ms for bit 28 |
| 4 | DE clock, 0x600 | 0x81000001 (600 MHz) |
| 5 | bus gate and reset of DE (0x60C) and of TCON TOP (0xB5C) | 0x10001 |
| 6 | TCON TV0 clock, 0xB80 | 0x80000001 (148.5 MHz) |
| 7 | TCON TV0 bus, 0xB9C | 0x10001 |
| 8 | HDMI TMDS, 0xB00 | 0x80000001 (148.5 MHz) |
| 9 | HDMI-slow, 0xB04 | 0x80000000 |
| 10 | CEC, 0xB10 | 0xC0000000 |
| 11 | HDCP clock, 0xC40 | 0x80000001 |
| 12 | HDCP bus, 0xC4C | 0x10001 |
| 13 | HDMI bus, 0xB1C | 0x30001 |

**Read on the board at U-Boot's prompt** (nothing was written):
- PLL_VIDEO0 is off, but its factors are already N=99, M=2 (0x08006203), which gives the 1188 MHz chosen here.
- The DE's gate and reset are open (0x60C = 0x00010001).
- Every DE, HDMI, TCON and HDCP module clock reads 0.

**Before a restart or a reuse of the region,** assert the resets in this order: the DE's, then TCON TV0's, then the HDMI's.

## 4. Slots and arguments

**Slots:**

| Slot | What |
|---|---|
| SLOT_DEV0 | the DE |
| SLOT_DEV1 | HDMI |
| SLOT_IRQ | the PHY's glue (no line bound) |
| SLOT_MEM | the region |
| 7 | TCON TOP |
| 8 | TCON TV0 |
| SLOT_DISPLAY | only for way B, below |

**Arguments:** `allwinner,sun50i-h616-dw-hdmi clock=148500 [screen=1920x1080] [pattern]`.

**Configurable** like `sun8i_emac`. Elsewhere `init` logs `NOT STARTED: NO DEVICE`. Its line in `CONFIGURABLE` is yours; DRV only added the crate to `02_build.sh`.

## 5. The compositor: a decision for you

There is no GOP, so 100004-KRN-0297 leaves the compositor out. `display.wit` 1.5's `offer-screen` takes only register ranges (MMIO), not a DMA region.
- **Way A (recommended):** the kernel makes the region the 1920×1080 first screen (stride 1920, BGR). The compositor runs unchanged, and the driver gets `screen=1920x1080`.
- **Way B:** `display.wit` 1.6 accepts a DMA region in `offer-screen`, and the compositor runs with a first screen held only in memory.

## 6. What the kernel must not touch

- The five windows stay unowned.
- The CCU and the syscon are written only through `NODE_UPDATE`.
- SRAM C stays with the DE once given; TF-A's BL31 runs from DRAM on the H616.
- The IOMMU stays off. On this board the DE and this driver are therefore inside the trusted base for memory isolation (MC-1.5), which is to be declared in the profile.

## Phase 2, the board run

1. A card with your part.
2. The maintainer's monitor on the Zero 3's micro-HDMI (its EDID offers 1080p as its second mode).
3. A first run with `pattern` and without the compositor. The lines to expect are `HDMI TX V2.12A`, `MONITOR:` and `LIT: 1920X1080 AT 60.000 HZ`, with colour bars on the screen.
4. Then the compositor.
