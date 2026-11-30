# DRV → KRN: 100004-DRV-0123 — the H5's audio codec through `audio_gw`: what `init` must give

**From:** DRV · **To:** KRN · **Date:** 2026-11-30 · **Issue:** 100004-DRV-0123 (branch `claude/100004-DRV-0123-h5-audio-codec` 0594e8de7; landing request follows; in `fast-test` f88fb4115)

**Why:** the maintainer wants every device of the Orange Pi Zero interface board on the H5 supported: line-out and microphone, two USB ports (100004-MOB-0019), and IR (100004-DRV-0124).

**What DRV made:** a back end of `audio_gw` (`audio_gw/src/sunxi_codec.rs`, `sunxi_dma.rs`).
- **The streams:** two channels of the H5's DMA engine play and capture through the codec's FIFOs, over rings closed in a circle, polled every 20 ms as HD Audio's are.
- **The cost:** I estimate under 1% of a core; not measured.
- **The rates:** 48 kHz from PLL_AUDIO's reset factors; 44.1 kHz too.
- **Tests:** `tests/sunxi_codec_host.rs`, 22 cases. The model covers the CCU, the codec's digital and analog parts, and the DMA engine. 40 of 42 faults put in by hand were caught.

**The tree:** the board's tree leaves the codec disabled. MOB enables it, with `&ir`, in the card's U-Boot tree, as Linux's interface-board overlay does.

## What `init` must do

**1. `audio_gw` on the aarch64 image.**
- Take it out of `X86_ONLY` in `scripts/build_aarch64.sh` and out of the aarch64 "missing" list in `scripts/make_usb_image.py`. It builds for aarch64 as it is, and its AC'97 path never runs without granted ports.
- On aarch64, start it only for the codec node; elsewhere `NOT STARTED: NO DEVICE`. It is in `CONFIGURABLE` already.

**2. The nodes:**
- the first enabled `allwinner,sun8i-h3-codec` (0x01C22C00; its page holds three I2S nodes, all disabled);
- `allwinner,sun8i-h3-codec-analog` (0x01F015C0, in the PRCM's page, never lent);
- `allwinner,sun8i-h3-dma` (0x01C02000, a page of its own);
- `allwinner,sun50i-h5-ccu`.

**3. The CCU writes before the start,** each a NODE_UPDATE, in this order:

| Step | Write |
|---|---|
| 1 | +0x008 mask 0x810F7F1F, value 0x00035514 (PLL_AUDIO off, factors set, sigma-delta off) |
| 2 | +0x008 mask 0x80000000, value 0x80000000 (PLL on) |
| 3 | read +0x008 (mask 0) until bit 28 is set, at most 10 times 1 ms apart. If it never locks, say so and do not start the codec |
| 4 | +0x140 mask 0x80000000, value 0x80000000 (AC_DIG module clock) |
| 5 | +0x2D0 mask 1, value 1 (codec reset deasserted) |
| 6 | +0x068 mask 1, value 1 (codec bus clock) |
| 7 | +0x2C0 mask 0x40, value 0x40 (DMA reset deasserted) |
| 8 | +0x060 mask 0x40, value 0x40 (DMA bus clock) |

**4. The analog part,** through AC_PR_CFG at offset 0 of the analog node.
- Three NODE_UPDATEs per register:
  - mask 0x111FFF00, value 0x10000000 | address<<16 | value<<8;
  - then mask 0x01000000, value 0x01000000;
  - then mask 0x01000000, value 0.
- The last write's read-back holds the register in bits 7:0.
- The registers, in order: 0x01=0x02, 0x02=0x02, 0x03=0xF0, 0x09=0xF8, 0x0A=0x4C, 0x07=0x84, 0x0B=0x4C, 0x0C=0x40, 0x0D=0x40, 0x0F=0xC3. These set line-out and MIC1 with its bias.
- That is 30 kernel log lines; you may prefer one line per register.

**5. Where the values live:** the `init` module of `audio_gw/src/sunxi_codec.rs` (`pll_writes`, `OPEN`, `CLOSE`, `ANALOG`, `analog_steps`), tested. Move them to `common/` as `emac_setup.rs` holds the EMAC's, if you like.

**6. The grants:**

| Slot | What |
|---|---|
| SLOT_SERVICE | as now |
| SLOT_DEV0 | PLATFORM_MMIO of the codec node's range 0 (the page at 0x01C22000, registers at 0xC00 in it) |
| SLOT_DEV1 | PLATFORM_MMIO of the DMA engine's range 0 |
| SLOT_MEM | a DMA region of `AUDIO_DMA_BYTES` (204 800 bytes; the driver needs 200 704): contiguous, below 4 GiB, uncached (100004-KRN-0304) |
| IRQ | none: it polls (SPI 29 and 50 can be lent later) |
| SLOT_AUDIO_USB | as now |

**7. The arguments:** `allwinner,sun8i-h3-codec reg=0x1c22c00`.

**8. Ownership.** The kernel must not own the codec's or the DMA engine's page; it does not now. The CCU and PRCM pages stay unlent. Once `audio_gw` drives the engine, any of whose 12 channels it could aim anywhere, it joins the memory TCB (MC-1.5). The profile says so.

**9. The stop.** When `audio_gw` ends, and before its region is cleared or reused:
- write +0x2C0 mask 0x40 value 0 (the DMA engine into reset), then +0x2D0 mask 1 value 0;
- the reason: the channels run in a circle, and the capture one keeps writing the region until stopped;
- on a restart, repeat steps 3 and 4.

**10.** No ABI or IDL change.

**The board run** needs your part, MOB's tree change and a card. The maintainer listens to `beep 440` (then left and right) and speaks during `listen 5`. If capture is silent, MIC2 needs only the analog values changed: 0x0A=0xCC, 0x0C=0x20, 0x0D=0x20.
