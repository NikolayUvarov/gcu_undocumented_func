# Orange Pi 4 Pro analogue audio: ES8389 over I2S4 — 205-DRV-0156 (the A733's side)

Host-tested register models only: `common/es8389.rs`, `common/a733_i2s.rs`, `common/tone.rs`, checked by
`tests/es8389_host.rs` and `tests/a733_i2s_host.rs` against models written from the same reading. That is not
evidence about the board (MC-12.1, MC-12.2). Nothing here has run on the board, and no service uses it yet (MC-12.3).

## Sources

The GPL sources stay outside the repository. They were read for register addresses, values, sequences and tables
only. No code or comments were taken.

| File | Origin | SHA-256 |
|---|---|---|
| `es8389.c` | upstream Linux `sound/soc/codecs/`, Everest Semiconductor, GPL-2.0-only; downloaded 2026-12-16, commit not recorded | `dc30c0030c126f02f4a8996cb6c39bd603898c13a127be9b144a3e989a32856e` |
| `es8389.h` | the same | `34492520b6f47d1b2d8067ec8aa13713611b4fed5ed260c2fced14ac3f351ba5` |
| `snd_sunxi_i2s.c` | `orangepi-xunlong/linux-orangepi` `3de7a14a69f9e1fcbfec914c972a5398f0abd6d9`, `bsp/drivers/sound/platform/`, Allwinner, GPL-2.0-or-later | `8a4dfe3e09bb0200628c8340a930ed68253e9f35f31c3afc699533d8fec1a98e` |
| `snd_sunxi_i2s.h` | the same | `784b4dcb1248fc85b8114b9a0f12d09c3b66af3dcecfb5ec84f37957eedddb17` |
| `ccu-sun60iw2.c` | the same tree, `bsp/drivers/clk/sunxi-ng/` | `1d32bb8555f8ff205d35210f638f9d42cc28aa9295c46963aa1c810d47b06d77` |
| `pinctrl-sun60iw2.c`, `pinctrl-sunxi.{c,h}` | the same tree, `bsp/drivers/pinctrl/` | `ab05ddccecd152edf3fafd238ade22299aebe3448646f02f0551edef0c6e1ec7`, `472a5e2adc86a57bc01a7bfcc6426a6b341380584e073bd067ccccd7a5097dce`, `64dce7ca6fa48e692ff8c318f4c5d23fd4e6b7515ddc8a83fe510f84e9efa528` |

The machine driver (`snd_sunxi_mach`) was not read. How `mclk-fp`, `mclk-fs` and `pll-fs` become clock rates below is
inferred from the codec's coefficient table and the I2S divider code.

## Board facts (DT and Linux, 2026-12-16)

- ES8389 at I2C 0x10 on TWI7 (`0x02517000`, `allwinner,sunxi-twi-v101`, 400 kHz). The DT node's compatible is
  `everest,es8388`, `everest,es8389`. The ES8389 driver binds.
- I2S4: `i2s4_plat@2536000`, reg `0x02536000 + 0xa0`, `allwinner,sunxi-snd-plat-i2s` (the driver's generic quirks:
  16 slots, TX0..TX3 select at 0x34..0x40, maps at 0x44..0x60). TX FIFO 128 words, `tdm-num` 4, DMA DRQ 7.
- `i2s4_mach`: I2S, 2 slots of 32 bits, I2S4 is the BCLK and LRCK master, `mclk-fp` = 11.2896 MHz and 12.288 MHz,
  `mclk-fs` 1, `pll-fs` 1 (CPU and codec).
- Pins: PK0 BCLK, PK1 MCLK, PK2 LRCK, PK3 DIN0, PK4 DOUT0, all function 4 (`pinctrl-sun60iw2.c`). Drive 20 mA, bias
  off.

## ES8389

The codec's registers, sequences and live state are in [es8389.md](es8389.md).

## I2S4 (sun60iw2)

**Registers:** CTL 0x00, FMT0 0x04, FMT1 0x08, INTSTA 0x0C, RXFIFO 0x10, FIFOCTL 0x14, FIFOSTA 0x18, INTCTL 0x1C,
TXFIFO 0x20, CLKDIV 0x24, TXCNT 0x28, RXCNT 0x2C, CHCFG 0x30, TXnCHSEL 0x34+4n, TXnCHMAP0/1 0x44+8n/0x48+8n,
RXCHSEL 0x64, RXCHMAP0..3 0x68..0x74, DEBUG 0x78, REV 0x7C.

**Fields:**
- CTL: GLOBAL_EN 0, RXEN 1, TXEN 2, mode 5:4 (1 = I2S and left-justified, chosen by the offset), SDO0..3_EN 8..11,
  LRCK_OUT 17, BCLK_OUT 18, RX_SYNC_EN 20.
- FMT0: slot width 2:0 (bits/4−1), sample resolution 6:4 (same code), BCLK polarity 7, LRCK period 17:8 (BCLKs per
  half frame − 1 for I2S), LRCK polarity 19 (0 = left while low).
- FMT1: TX/RX PDM 1:0 and 3:2, sign extension 5:4, TX_MLS 6, RX_MLS 7.
- FIFOCTL: TXIM 2 (1 = sample in the word's low bits), FRX 24, FTX 25 (self-clearing).
- FIFOSTA: TX room 23:16 (128 when empty), TXE 28.
- INTSTA: TXU 6. INTCTL: TXDRQEN 7.
- CLKDIV: MCLK_DIV 3:0, BCLK_DIV 7:4, MCLKOUT_EN 8.
- CHCFG: TX slot count − 1 at 3:0.
- TXnCHSEL: enables 15:0, slots − 1 at 19:16, MSB offset 21:20.
- TX0CHMAP1 maps slots 0..7, TX0CHMAP0 slots 8..15, a nibble each.

**Divider codes.** CLKDIV's MCLK and BCLK fields divide the module clock:

| ratio | 1 | 2 | 4 | 6 | 8 | 12 | 16 | 24 | 32 | 48 | 64 | 96 | 128 | 176 | 192 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| code | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |

The driver truncates `pll / mclk`. The model requires exact ratios.

**48 kHz, 16-bit samples in two 32-bit slots, I2S4 master, module clock 12.288 MHz** (the vendor arrangement with
`pll-fs` 1):

| register | value |
|---|---|
| FMT0 | `0x00001F37` |
| FMT1 | `0` |
| CLKDIV | `0x131` (MCLK ÷1 = 12.288 MHz, BCLK ÷4 = 3.072 MHz = 64 fs) |
| CHCFG | `1` |
| TX0CHSEL | `0x00110003` |
| TX0CHMAP0 / TX0CHMAP1 | `0xFEDCBA98` / `0x76543210` |
| FIFOCTL | TXIM set |
| CTL after enable | `0x00060011` |
| CTL after start | `0x00060115` |

From a 24.576 MHz module clock, CLKDIV is `0x152` (÷2, ÷8).

**Order** (vendor):
1. init (FMT1 cleared, RX sync off);
2. format (mode 1, TXn and RX offset, MSB first, normal polarities, BCLK and LRCK out);
3. slots (width 7, period 31);
4. MCLK divider, MCLK out, BCLK divider;
5. resolution, TXIM, map, channel enables;
6. CCU module clock, then GLOBAL_EN;
7. prepare: FTX ten times 1 ms apart, `TXCNT=0`;
8. start: TXDRQEN, SDO0, TXEN.

Stop flushes until FIFOSTA shows 128 (unbounded in the driver, bounded in the model), waits 250 µs, then clears TXEN
and SDO0. hw_free clears GLOBAL_EN and gates the clock.

**Polled feed.** No DMA. With TXIM, each TXFIFO write is one channel's sample in bits 15:0, left then right. The model
writes only as many words as FIFOSTA's room shows and stops at a deadline. 128 words is 64 frames, 1.33 ms at 48 kHz,
so the feeding thread must not stall longer than that. INTSTA bit 6 shows an underrun. Whether it clears by writing 1
is not confirmed.

## CCU (base 0x02002000) for I2S4

These are for the caller's clock setup. The models contain no CCU code.

- **I2S4 module clock** (`i2spcm4`) at +0x1240:
  - gate bit 31;
  - source 26:24: 0 pll-audio0-4x, 1 pll-audio1-div2, 2 pll-audio1-div5, 3 pll-peri0-200m;
  - M 4:0, dividing by M+1 (1..32).
- **Bus gate** +0x124C bit 0. **Reset** +0x124C bit 16 (1 = released).
- **pll-audio0-4x** +0x0260:
  - enable 31, LDO 30, lock enable 29, lock 28, output 27, N 15:8;
  - fixed at 90.3168 MHz (4 × 22.5792) by a sigma-delta pattern;
  - pattern 0 at +0x268 = `0xA002872B`, pattern 1 at +0x26C bits 31 and 27, with n 75, m 20.
- **pll-audio1** +0x0280:
  - enable 31, LDO 30, lock enable 29, lock 28, output 27, N 15:8, 1.8–3.096 GHz;
  - sigma-delta at +0x288 and +0x28C;
  - div2 output divides by bits 22:20 + 1, div5 output by bits 18:16 + 1;
  - the vendor's note gives div5 a default of 614.4 MHz (24.576 MHz × 25).
- **Auto gates** for these outputs at +0x191C bits 0..2.

**Candidates.** Read +0x260, +0x268, +0x26C, +0x280, +0x1240 and +0x124C while Linux plays first.

- **48 kHz.** I2S4 from pll-audio1-div5 at 614.4 MHz ÷25 = 24.576 MHz: +0x1240 = `0x82000018`, CLKDIV `0x152`. The
  vendor's 12.288 MHz module clock (CLKDIV `0x131`) cannot come from 614.4 MHz ÷ (1..32), so Linux must retune
  pll-audio1 or its divider.
- **44.1 kHz.** From pll-audio0-4x:
  - ÷4 = 22.5792 MHz: +0x1240 = `0x80000003`, CLKDIV `0x152`;
  - ÷8 = 11.2896 MHz: +0x1240 = `0x80000007`, CLKDIV `0x131`.

## Pins (PIO 0x02000000, bank K at +0x580)

- CFG0 +0x580: PK0..PK4 = 4 → bits 19:0 = `0x44444`.
- Drive +0x5A0: 20 mA is level 1 → bits 19:0 = `0x11111`.
- Pull +0x5B0: bits 9:0 = 0.

## Bring-up order for the service

1. TWI7 with a client for 0x10.
2. The CCU: I2S4 bus gate and reset, then the module clock. Then pins PK0..PK4.
3. I2S4 setup up to GLOBAL_EN, so MCLK, BCLK and LRCK run.
4. Codec:
   1. probe (init and standby);
   2. configure (48 kHz, 12.288 MHz, S16);
   3. volume.
5. Start:
   1. I2S4 prepare;
   2. codec bias on, then unmute;
   3. I2S4 start;
   4. a bounded feed of `tone::Tone`;
   5. check the underrun flag.
6. Stop:
   1. codec mute;
   2. I2S4 stop;
   3. codec standby;
   4. I2S4 disable;
   5. gate the CCU clock.

This differs from Linux in three places:
- Linux may run codec init before MCLK exists (its "static mclk" path).
- Linux stops the I2S clocks before the codec's delayed standby.
- Linux mutes after the TX stop.

Here MCLK runs throughout the codec's state changes, and mute comes first.

## Linux's live I2S4 and clock words (2026-12-16)

These were read through `/dev/mem` while the same 48 kHz tone played (`166cc4ff…`):

- **The module clock.** CCU+0x1240 = 0x82000018: on, source 2 (pll-audio1-div5), ÷25. From 614.4 MHz that is
  24.576 MHz, assuming the PLL runs at 614.4 MHz.
- **The audio PLLs.** CCU+0x260 = 0xF9145500, +0x26C = 0xB8000000, +0x280 = 0xF9147F00, +0x28C = 0x30000000.
- **I2S4 (0x02536000).**
  - CTL 0x00060013; FMT0 0x00001F37 (32-bit slots, 16-bit samples, LRCK period 32 BCLKs a half, so 64 a frame).
  - FMT1 0x00000000; ISTA 0x10; FCTL 0x000400F1; FSTA 0x10800188; INT 0x08.
  - **CLKDIV 0x00000182**: MCLK code 2, BCLK code 8, MCLK out on.
  - CHCFG 0; TX select 0x00100000 each; maps 0xFEDCBA98 / 0x76543210.
- **The CLKDIV question.** 48 kHz × 64 BCLKs is 3.072 MHz, which is ÷8 of 24.576 MHz. The divider table above maps
  code 8 to ÷24, which would give 1.024 MHz (16 kHz at 64 fs). Either the sun60i I2S codes BCLK differently (code 8 =
  ÷8), or the module clock is not 24.576 MHz.
  - **Open.** The model writes 0x152 (code 5 for ÷8 by the table) and is not confirmed.
  - Next: read the vendor I2S driver's sun60i divider path, or measure BCLK.
- MCLK code 2 gives ÷2 = 12.288 MHz (256 fs) under either reading.

## Only the board can confirm

- **Codec identity:**
  - the VERSION (0xFF) value, which decides whether the version-0 DAC reset applies;
  - the chip ID at 0xFD/0xFE;
  - DVDD's voltage.
- **Codec registers while Linux plays**, from regmap `7-0010`:
  - whether `0x2A` and `0x49` carry a slot count;
  - `0x44` routing and the DAC volume.
- **I2S4 registers while Linux plays:**
  - TX0CHSEL bits 21:20, the data-late offset, which the vendor driver takes from the machine (expected 1 for I2S);
  - CLKDIV and the CCU registers above, at 48 kHz and at 44.1 kHz.
- **The output path:**
  - which jack HPOL/HPOR reach;
  - whether an amplifier with a PA-enable GPIO sits after it (the vendor I2S driver supports PA pins; DT `pa-pin`?);
  - any mute GPIO.
- **Clocks and pins:**
  - whether the codec takes MCLK from PK1 or from BCLK (`everest,mclk-src`);
  - PK's I/O voltage;
  - what DT's `clk_i2s_asrc` handle points to (the CCU has no I2S4 ASRC clock).
- **The feed:** whether the polled feed keeps up without underruns, and INTSTA's clear semantics.
