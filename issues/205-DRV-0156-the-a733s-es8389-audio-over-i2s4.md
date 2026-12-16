# 205-DRV-0156 — the A733's audio: the ES8389 codec over I2S4

**Type:** driver (a codec and an I2S controller) · **Owner:** `DRV` (the Claude session's) · **Priority:** P2 · **Status:** open (2026-12-16: Linux reference only) · **Blocked by:** an I2C7 client for the codec and I2S4/DMA grants (KRN); the maintainer's ears for the checks · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-11.4, MC-12.1, MC-12.3

## Problem

The A733 audio request (P2): the board's analogue audio is an ES8389 at I2C7 0x10 with I2S4 (`2536000.i2s4_plat`;
ALSA lists HDMI on I2S3 and I2S4 with ES8389 on Ubuntu). MIND has neither driver. HDMI audio is separate.

## Plan

1. Read Linux's state while it plays, read-only: the codec's registers over I2C7 (regmap debugfs `7-0010`), and
   I2S4's and the audio PLL's registers.
2. A host-tested model of the ES8389's power-up, clock, mute and routing sequence, from its datasheet and the vendor
   driver (read for facts only), and of I2S4's frame format.
3. KRN: I2C7 as a `sunxi_i2c` instance with a badge for 0x10, I2S4's page, its DMA channel or a polled FIFO.
4. On the board: bounded playback of a known tone, then bounded capture, and checks that the left and right
   channels are the right ones. All with the maintainer listening, in one batched visit.

## Acceptance criteria

- [ ] On this board (MC-12.1), the maintainer hears a bounded tone on the stated output.
- [ ] Capture of a bounded clip whose level matches its source.
- [ ] Channel identity confirmed.
- [ ] Mute and volume steps without clicks above the stated level.

## Models, 2026-12-16

`claude/205-DRV-0156-a733-audio-models` 4b8fdf156, merged into the bench branch:
- `common/es8389.rs`: register map, init, bias, mute and standby as operation lists over a `Bus`, and the
  48 kHz / 44.1 kHz settings for 256 fs MCLK;
- `common/a733_i2s.rs`: I2S4's registers, the I2S format and dividers, and a polled TX FIFO feed with a deadline;
- `common/tone.rs`: a fixed-point sine;
- `hwdocs/a733-audio.md`: sources, CCU and pin values, open questions.

Host tests: es8389 11, a733_i2s 10. Nothing has run on the board.

**What playing needs next:**
- KRN: TWI7 (0x02517000) as a `sunxi_i2c` instance with a read-write badge for 0x10;
- I2S4's page (0x02536000);
- its CCU clocks (+0x1240, +0x124C, pll-audio1) and PK0..PK4 at function 4;
- a service, an `audio_gw` back end, that runs the sequences.

Before choosing clock values: read Linux's I2S4 TX0CHSEL, CLKDIV and the CCU audio registers while it plays.

## Linux's clock and codec words while it plays, 2026-12-16

Under Ubuntu on this board, at the maintainer's leave to MOB of 2026-12-16 (≤ 5 s, low level). `aplay -D plughw:1,0`
played a 4 s, 1 kHz, -30 dBFS tone on card 1 (`sndi2s4`), exit 0. No mixer or ALSA setting was changed. Registers
were read read-only during play; the full dump is private, `~/mind-wt/a733-notes/bench1216b/audio-linux.txt`.
- **CCU.**
  - The I2S4 module clock +0x1240 = 0x82000018: on, from pll-audio1-div5, divided by 25.
  - Bus gate and reset +0x124C = 0x00010001.
  - pll-audio0 +0x260 = 0xF9145500, +0x26C = 0xB8000000.
  - pll-audio1 +0x280 = 0xF9147F00, +0x28C = 0x30000000.
- **I2S4 while playing.**
  - CTL 0x00060117, FMT0 0x00001F37, FMT1 0, CLKDIV 0x00000182.
  - CHCFG 0x00000001, TX0CHSEL 0x00110003, TX0CHMAP 0xFEDCBA98 / 0x76543210.
  - FMT0, CHCFG and TX0CHSEL are the model's values. CLKDIV (0x182) is not the model's 0x152, and CTL has RX on too.
- **The codec.** Many words differ from upstream's sequence: for example 0x07 = 0xC0, 0x08 = 0x01, 0x09 = 0xD1,
  0x16 = 0x12, 0x18 = 0x31, 0x19 = 0x0E. 0x20 = 0x40 = 0x60 (16-bit), 0x46 = 0x47 = 0xBF (0 dB). So the vendor's
  es8389 driver differs from upstream; MIND should take the board's words.
- **Next.** Fit the models to these words, then KRN's TWI7 and I2S4 grants (requested 0219d7eec).

## Related

[205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md) (the C615's microphone, a USB alternative).
