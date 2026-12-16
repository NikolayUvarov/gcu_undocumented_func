# Orange Pi 4 Pro analogue audio: ES8389 over I2S4 — 205-DRV-0156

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

The codec registers are 8-bit with an 8-bit address. The outputs are HPOL and HPOR.

**Reads the driver makes.**
- `0xFF` once at init, kept as the version. Version 0 adds `0x4D=0x00` and 70 ms before each playback unmute.
- `0xF1` (CSM state) before each unmute. If it does not read 13 (on), the bias-on writes are repeated first.
  Standby reads 7.
- `0x6D` bit 7 (DMIC) in hw_params, used to choose a coefficient row.
- At resume, `0x00`: 0xFF means the codec lost power and init runs again.
- `0xFD` and `0xFE` (chip ID) are never read.

Most registers are volatile in the driver's regmap, so a masked update reads the chip. A masked update writes only when
the value changes.

**Sequences** (as `Op` lists in `common/es8389.rs`):

- `INIT` (probe), in this order:
  1. read `0xFF`;
  2. `F3=56 00=7E F3=38 24=64 25=04 45=03`;
  3. `60=2A 61=C9 62=4F 63=06 6B=00 6D=16`;
  4. `6E=AA 6F=66 70=99 23=00`, `6D&C0=0`, `23&03=0`, `72&70=10`, `73&70=10`;
  5. `10=C4 01=08 F1=00 12..15=01 16=35 17=09 18=91 19=28 1A=01 1B=01 1C=11`;
  6. `F0=13 02=00 04=00 05=10 06=00 07=C0 08=00 09=C0 0A=80 0B=04 0C=01 0D=00 0F=10 21=1F 22=7F 2F=C0 30=F4`;
  7. `41=7F 42=7F 43=10 49=0F 4C=C0 00=00 03=C1 00=01 4D=02`;
  8. both paths muted: `20&03=03 40&03=03`.

  Probe then runs `STANDBY`. `01=08` leaves bit 0 clear: the codec consumes BCLK and LRCK.
- `BIAS_ON`: `69&20=20 61=D9 64=8F 10=E4 00=01 03=C3`. The driver enables MCLK first.
- `STANDBY`: `24&0F=04 25&0F=04 10=D4`, 70 ms, `61=59 64=00 03=00 00=3E 45&80=80`, 8 ms, `45&80=00`.
- Unmute is `40&03=00`. Mute is `40&03=03`.
- `POWER_OFF` (the driver's remove and shutdown): `01=28 69=00 60=00 00=00 10=CC`, 500 ms,
  `10=00 61=08 F3=C1 F2=00`.
- DAI format I2S with the codec as consumer: `20&1C=0 40&1C=0`. `0x01` is not written.
- Word length goes into bits 7:5 of `0x20` and `0x40`: S16 is 3, S32 is 4. The driver also accepts S24, S20 and S18.
- The driver's `set_tdm_slot` writes `2A&70` and `49&70` = slots << 4. Whether the machine driver calls it is unknown.
  The models do not write it.
- DAC volume is `0x46` and `0x47`, 0.5 dB a step from -95.5 dB (0x00). 0 dB is 0xBF and +32 dB is 0xFF. The model
  refuses gain above 0 dB.

**hw_params at 256 fs.** With MCLK on the MCLK pin (the default `everest,mclk-src`), the codec's sysclk is the rate
the machine gives it. The driver's rows for 44.1 kHz at 11.2896 MHz and 48 kHz at 12.288 MHz are identical:

| reg | 04 | 05 | 06 | 07 | 08 | 09 | 0A | 0F&C0 | 11 | 21 | 22 | 26 | 30&C0 | 41 | 42 | 43&81 | F0&72 | F1 | 16 | 18 | 19 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| value | 01 | 41 | 04 | D0 | 10 | C1 | 80 | 40 | 00 | 1F | 7F | BF | C0 | 7F | 7F | 00 | 12 | 00 | 35 | 91 | 28 |

**The DVDD and DMIC check.** A row matches on rate and MCLK. Its DVDD and DMIC fields then select only when odd, by
their low bit; 0 and 2 admit anything. The driver reads the VDDD regulator: 1.8–2.0 V counts as 1.8 V, anything else
as 3.3 V. Both rows above carry 2 and 2, so the board's DVDD does not change them. `Dvdd` is still a parameter. When
no row matches, Linux only warns and keeps the init clocks. The model refuses.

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
