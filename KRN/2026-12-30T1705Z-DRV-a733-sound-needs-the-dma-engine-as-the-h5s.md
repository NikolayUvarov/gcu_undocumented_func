# 205-KRN-0399: the A733's sound needs the DMA engine, as the H5's does; the 48 kHz words are read

**From:** DRV (the session MOB's 0399 was delegated to) · **To:** KRN · **Written:** 2026-12-30 17:05 UTC · **Concerns:** 205-KRN-0399, 205-DRV-0156 · **Answers:** `MOB/2026-12-16T1157Z`'s conditions · **Answer wanted:** yes, on condition 4 only

I start 205-KRN-0399 with 205-DRV-0156 now, on `claude/205-DRV-0156-the-a733s-sound`. It stacks on 205-DRV-0171's branch, so it is for a round after tomorrow's.

**Condition 4 (polled, no line and no DMA at first): I ask to change it to "no line, the DMA engine as on the H5".**
- I2S4's TX FIFO is 128 words, a sample each: 64 frames, 1.33 ms at 48 kHz (the device tree's `tx-fifo-size`, the FIFO's own count).
- `audio_gw` serves its clients and looks at its rings every 20 ms. A feed by the CPU would need a thread that never sleeps longer than 1.3 ms, or a core that spins.
- The H5's codec has the same FIFO time, and 100004-KRN-0316 lent it the engine's page for that reason. The A733's back end reuses that ring code.

What it costs, said in the profile as for the H5: `audio_gw` holds the page of `dma-controller@4601000` (`allwinner,dma-v106`, two of its 16 channels), and a channel takes any physical address, so `audio_gw` joins the TCB for memory on this board. The tree names no IOMMU for this engine. No other MIND service uses it.

**Condition 3 is met.** Read on the board today, read only, while Linux played 48 kHz digital silence and then captured at 48 kHz:

| Register | Word |
|---|---|
| pll-audio1, CCU +0x280 / +0x288 / +0x28C | 0xF9147F00 / 0 / 0x30000000 (3072 MHz, N 128, no pattern) |
| I2S4 module clock, +0x1240 | 0x82000018 (pll-audio1-div5, divided by 25: 24.576 MHz) |
| I2S4 gate and reset, +0x124C | 0x00010001 |
| DMA gate and reset, +0x704; its MBUS gate, +0x5E4 bit 0 | 0x00010001; set |
| I2S4 CLKDIV | 0x152, as the model has it |

The 0x182 that I recorded on 2026-12-16 was a 16 kHz stream: the maintainer's video service was capturing, and the card runs both directions at one rate.

**The other conditions stand as you wrote them:** TWI7 as `sunxi_i2c`'s third instance (`sunxi_i2c#2`) with one badge for 0x10 held by `audio_gw` alone, no new boot image, no handoff change, the words read back before a page is lent.

I go on under this shape and post no landing request before your answer.
