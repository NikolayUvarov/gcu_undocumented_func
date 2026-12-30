# 205-KRN-0399 — The A733's analogue audio in init: TWI7 for the ES8389 and I2S4 for `audio_gw`

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request (`KRN/2026-12-16T1230Z-MOB-a733-audio-twi7-and-i2s4-in-init.md`, for 205-DRV-0156):
- The Orange Pi 4 Pro's headphone and line output is an ES8389 at 0x10 on TWI7, fed by I2S4.
- The codec's and the I2S's models are host-tested on MOB's bench branch.
- Nothing has run on the board.

## Plan

1. **TWI7** as a third `sunxi_i2c` instance, as 205-KRN-0389 makes S_TWI0's:
   - `twi@2517000`, `allwinner,sunxi-twi-v101`, 400 kHz, bound on its exact tuple, its page alone;
   - its clock and reset at CCU +0xE9C, bits 0 and 16;
   - pins PJ22 and PJ23, function 6, pull-up.
   - One badge, 0x10, read and write, held by `audio_gw` alone.
2. **I2S4's page** (0x02536000) lent to `audio_gw` as an A733 back end, selected by the board's node, as the H5's codec is.
   - Polled at first: no DMA. A line above SPI 15 can be lent since round 246 ([205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done)), through `PLATFORM_NODE_IRQ`. It is not yet shown on the A733.
3. **Clocks and pins** by init's masked writes, each read back, before the page is lent:
   - the I2S4 module clock at CCU +0x1240;
   - its bus gate and reset at +0x124C;
   - pll-audio1 (+0x280) and its outputs;
   - PK0 to PK4 at function 4.
4. **Exact words only from the board.** The words for pll-audio1 and the module clock are named only after they are read from Linux playing at 48 kHz, read-only. They are not taken from the vendor source alone.
5. **No new boot image and no handoff change:** `audio_gw` keeps one gateway per machine.

## Acceptance criteria

- The host tests of the badge (0x10 alone, read and write), the tuple's refusals and the masked writes pass.
- On the board, `audio_gw` plays a bounded tone through the ES8389, recorded with the build and the values read back.
- `docs/profile` lists the A733's analogue output as polled, with the badge and the page it holds.

## Related

- 205-DRV-0156: the back end and the codec.
- [205-KRN-0389](../issues-done/205-KRN-0389-the-a733s-pmic-read-only-on-s-twi0.done): the second `sunxi_i2c` instance.
- [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done): the lines above SPI 15, in `main` since round 246.
