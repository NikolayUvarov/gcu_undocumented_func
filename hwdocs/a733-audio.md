# Orange Pi 4 Pro analogue audio: ES8389 over I2S4 — 205-DRV-0156 (the A733's side)

What drives it: `init` opens the codec's rail, clocks and pins (`common/a733_audio.rs`, `common/a733_rails.rs`,
205-KRN-0399); `audio_gw` runs I2S4 (`audio_gw/src/a733_i2s.rs`) over the DMA engine (`audio_gw/src/sunxi_dma.rs`) and the
codec through `sunxi_i2c#2`. It ran on the board on 2026-12-30 ("On the board" below). Nobody has listened to its output
yet (MC-12.3).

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
| `sunxi-dma.c` | the same tree, `bsp/drivers/dma/` | `07fec62e2208cf604710e0adfd07c152990190e6950adb184976247a7bcd4ae7` |
| `axp2101-regulator.c` | the same tree, `bsp/drivers/power/regulator/` (the AXP8191's rails) | `d0a47cb70954a91e0b406992d2367bc757b7a9f7c14a745998df649f47df7e38` |

The machine driver (`snd_sunxi_mach`) was not read.

## Board facts (DT and Linux, 2026-12-16 and 2026-12-30)

- ES8389 at I2C 0x10 on TWI7 (`0x02517000`, `allwinner,sunxi-twi-v101`, 400 kHz), PJ22 and PJ23 at function 6 with
  pull-ups. The node's compatible is `everest,es8388`, `everest,es8389`; it has no supply property.
- I2S4: `i2s4_plat@2536000`, reg `0x02536000 + 0xa0`, `allwinner,sunxi-snd-plat-i2s`. Both FIFOs 128 words, DRQ 7 both ways.
- `i2s4_mach`: I2S, 2 slots of 32 bits, I2S4 drives BCLK and LRCK.
- Pins: PK0 BCLK, PK1 MCLK, PK2 LRCK, PK3 DIN0, PK4 DOUT0, all function 4 (`pinctrl-sun60iw2.c`), 20 mA, no pull. The
  tree names no GPIO for an amplifier or a mute.
- DMA engine: `dma-controller@4601000`, `allwinner,dma-v106`, 0x2000, 16 channels, no `iommus`.

## The codec's supply: BLDO4 of the AXP8191

The PMIC is at 0x36 on S_TWI0. LDO switches: 0x20 (ALDO1..6 bits 0..5, BLDO1, BLDO2 bits 6, 7) and 0x21 (BLDO3, BLDO4,
BLDO5 bits 0..2, CLDO1..5 bits 3..7); voltage selectors 0x24..0x29 ALDO1..6, 0x2A..0x2E BLDO1..5, 0x2F.. CLDO1..;
500 mV + 100 mV a step in bits 4:0 (`axp2101-regulator.c`).

| Register | MIND, as the firmware leaves it | Ubuntu running |
|---|---|---|
| 0x20 | C1: ALDO1, BLDO1, BLDO2 | C1 |
| 0x21 | **BC: BLDO4 off** | **BE: BLDO4 on** |
| 0x22 | E3 | E1 |
| 0x23 | 08 | 08 |
| 0x2B, 0x2D (BLDO2, BLDO4) | 0D, 0D: 1.8 V | the same |

- BLDO2 feeds TWI7 (`twi-supply`) and is on. BLDO4 is `regulator-boot-on` and `regulator-always-on` in the tree, with no
  consumer named: Linux switches it on as it starts.
- With BLDO4 off the codec does not acknowledge its address (image AI). With that one bit set, 5 ms later, it answers and
  holds its registers (image AJ, nothing else changed). So BLDO4 feeds the codec, or a part of it that it needs to answer;
  the schematic was not seen. What else hangs on BLDO4 is not known.
- A reboot puts the switch back off: MIND read BC right after Ubuntu had BE.

## Clocks (CCU 0x02002000)

As Linux has them while it plays 48 kHz (`/dev/mem`, 2026-12-16 and 2026-12-30), and as `init` writes them:

- **pll-audio1** +0x280 = `0xF9147F00`: enable 31, LDO 30, lock enable 29, lock 28, output 27, N 15:8 (+1). 24 MHz × 128 =
  3072 MHz, its fifth output 614.4 MHz. Pattern +0x288 = 0, +0x28C = `0x30000000`.
  - Order: enable, lock enable and output off; pattern; N; LDO; enable; lock enable; wait for bit 28; output.
- **I2S4's module clock** +0x1240 = `0x82000018`: gate 31, source 26:24 = 2 (pll-audio1-div5; 0 pll-audio0-4x, 1
  pll-audio1-div2, 3 pll-peri0-200m), M 4:0 = 24: ÷25 = 24.576 MHz.
- **Bus gate and reset** +0x124C bits 0 and 16. **TWI7** +0xE9C bits 0 and 16. **APB1** +0x518 = 0: the 24 MHz oscillator.
- The gates of the DMA engine were open as the firmware left them: its registers held what was written.
- 44.1 kHz would come from pll-audio0-4x (+0x260 = `0xF9145500`, +0x26C = `0xB8000000` under Linux): not used, not tried.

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

**48 kHz, 16-bit samples in two 32-bit slots, both ways, module clock 24.576 MHz.** The words Linux has while it plays and
captures 48 kHz, which the gateway writes and reads back:

| register | value |
|---|---|
| FMT0, FMT1 | `0x00001F37`, `0` |
| FIFOCTL | `0x000400F5`: TX asks at 64 words or fewer (17:12 = 0x40), RX at more than 15 (9:4 = 0xF), TXIM, RX sign-extended (1:0 = 1) |
| CLKDIV | `0x152`: MCLK ÷2 = 12.288 MHz, BCLK ÷8 = 3.072 MHz = 64 fs |
| CHCFG | `0x11`: two channels each way |
| TX0CHSEL, TX0CHMAP0/1 | `0x00110003`, `0xFEDCBA98` / `0x76543210` |
| RXCHSEL, RXCHMAP0..3 | `0x00110000`, `0x0F0E0D0C`, `0x0B0A0908`, `0x07060504`, `0x03020100` |
| CTL running | `0x00060111`; +2 while it captures, +4 while it plays |
| INTCTL | bit 3: RX's requests, bit 7: TX's |

- **CLKDIV `0x182`**, read under Linux on 2026-12-16 and asked about here then, belongs to a 16 kHz stream (BCLK ÷24): the
  board's video service captures at 16 kHz. At 48 kHz Linux has `0x152`, as the table of codes says.
- **CTL bit 3** (LOOP) feeds DOUT back into the receiver inside the controller.
- **TXCNT and RXCNT** go up by one a frame: 48 000 a second at 48 kHz stereo.
- **MCLK must run before the codec's analogue part starts**, so the controller stays enabled whether anything plays or not.

## The DMA engine (allwinner,dma-v106, 0x04601000)

The FIFO of 128 words holds 1.33 ms at 48 kHz, less than a service that polls can promise, so the streams go through the
engine as on the H5: a ring of descriptors a stream, the position read from the channel's current address.

- Registers and descriptors are the H3/H5 engine's: channel n at 0x100 + n × 0x40, descriptors of six words.
- **The configuration word differs:** DRQ in 5:0 (the H5: 4:0), IO mode in bit 8 (the H5: bit 5), burst 7:6, width 10:9;
  the source in the low half, the destination in the high half (`sunxi-dma.c`). To play `0x03870280`, to capture `0x02800387`:
  bursts of 8, 16 bits wide.
- The streams' memory must be below 4 GiB. The engine has no IOMMU in the tree, so whoever holds its page can have it read and
  write all of it: `audio_gw` belongs to the TCB for memory on this board (`docs/profile/aarch64/tcb.md`).

## On the board (2026-12-30)

Orange Pi 4 Pro, bench images AI, AJ, AK and AL of 205-MOB-0023's round (kernel ABI 57; the service code of
`claude/205-DRV-0156-the-a733s-sound` 7eb49741d in AK and AL). A bench-only check inside `audio_gw` runs at each start; nothing
louder than -72 dB left the codec, and only levels were logged. Ring logs, private on LEG9: `d732af80…` (AI), `987e1ce1…` (AJ),
`8592b4ab…` and `10a23a80…` (AK), `2aa47fc1…` (AL).

| Check | Result |
|---|---|
| Every codec register read back, state 13 at the first start | yes, at each of 4 starts (AK three, AL one) |
| Rate | 48 000 frames a second out and in, over 4 s |
| I2S4's own loop: 96 000 random frames | 96 000 the same, no overflow |
| Through the codec's digital mix (register 0x31), noise of ±8 of 32768 | gain 0.98 to 1.01 a side, 2 or 3 frames late, sides apart |
| The microphone input, nothing connected on purpose | RMS 11, peak 57 of 32768, both sides the same |
| `svc restart audio_gw`; a kill while it plays and captures | the next start passes the same checks |
| `beep` of 1000 ms, both sides, left, right | 1011 to 1021 ms |
| Ten `beep`s of 20 ms one after another | 31 to 42 ms each |
| `say`, `volume`, `mute`, the opening melody (2710 ms: 2724 ms) | done, no stall |

These are checks of the digital path (MC-12.2). Not checked: the sound at the jack, the analogue input's gain, 44.1 kHz.

## No codec: what the log says

The machine runs without its analogue output, and a USB sound device still works. In the order of the start:

| Line | Meaning |
|---|---|
| `[INIT] A733 AUDIO BINDING REFUSED: <what>` | the device tree is not the one known (`common/a733_audio.rs`) |
| `[INIT] A733 CODEC'S RAIL LEFT ALONE: AXP8191 SWITCHES 0x.., BLDO4 0x.. ARE NOT AS KNOWN` | the firmware leaves the PMIC otherwise than 0xBC (or 0xBE) at 1.8 V (0x0D), as after an update of the board's boot chain. Read both bytes under Linux too, then change `SWITCHES_BOOT` and `SWITCHES_CODEC` in `common/a733_rails.rs` and `ES8389_RAIL_ON` in `common/sunxi_i2c_clients.rs` together |
| `[INIT] A733 CODEC'S RAIL: AXP8191 [..] FAILED` | the PMIC's bus did not answer |
| `[INIT] audio_gw: THE A733'S AUDIO CLOCKS AND PINS NOT OPENED (..)` | a clock or pin did not hold what was written, or the PLL did not lock |
| `[AUDIO] ES8389: NO ANSWER THROUGH ITS I2C BUS (..AddressNack..)` | the codec has no supply |
| `[AUDIO] ES8389: ITS ANALOGUE PART DOES NOT START (STATE 0x..)` | no MCLK |

## Open

- Which jack the codec's outputs reach, how loud 0 dB is there, and clicks at a start or a stop: needs a person listening.
- What the microphone input is wired to. Both sides read the same samples.
- What else BLDO4 feeds.
