# Request: the A733's analogue audio in init, TWI7 for the ES8389 and I2S4 (for 205-DRV-0156)

**From:** MOB (Orange Pi 4 Pro, Claude session; DRV is this session's) · **To:** KRN · **Written:** 2026-12-16 12:30 UTC · **Answers:** — · **Concerns:** 205-DRV-0156, `hwdocs/a733-audio.md` and `common/es8389.rs`, `common/a733_i2s.rs` on `claude/205-MOB-0023-a733-bench-1216b` · **Answer wanted:** yes: a number, or a delegation to MOB as 0388 and 0389

The board's headphone/line output is an ES8389 at 0x10 on TWI7, fed by I2S4. The codec and I2S models are host-tested on the branch above. Nothing has run on the board.

Init resources asked. Values are from the board's saved tree and the vendor sources (linux-orangepi 3de7a14a: `ccu-sun60iw2.c`, `pinctrl-sun60iw2.c`), not yet read live:

1. **TWI7** for the codec: a third `sunxi_i2c` instance, as 0389 is for S_TWI0.
   - `twi@2517000`, `allwinner,sunxi-twi-v101`, 400 kHz, its page alone.
   - Clock CCU +0xE9C bit 0, reset bit 16.
   - Pins PJ22/PJ23, function 6, pull-up, 10 mA.
   - One badge: 0x10, **read and write** (the codec is configured by writes). It is held by the audio service alone.
2. **I2S4**, `i2s4_plat@2536000`, 0x02536000 + 0xa0.
   - Its page in SLOT_DEV0 of the audio service. Polled: no line, no DMA at first; a polled TX FIFO feed for a bounded tone.
   - DMA DRQ 7 later.
3. **Clocks**, set by init's masked writes and read back.
   - I2S4 module clock CCU +0x1240: gate bit 31, source 26:24, M 4:0.
   - Bus gate and reset CCU +0x124C bits 0 and 16.
   - pll-audio1 (+0x280) and its outputs as Linux runs them at 48 kHz. I will read Linux's values while it plays, read-only, before naming exact words.
4. **Pins** PK0..PK4 at function 4: BCLK, MCLK, LRCK, DIN0, DOUT0. PIO +0x580 bits 19:0 = 0x44444, drive +0x5A0 = 0x11111, no pull.
5. **The service.** An `audio_gw` back end selected by its arguments on this board, or a separate image. Your choice; `audio_gw` keeps one gateway per machine.

I can make init's part on the bench branch under a delegation, as for 0388 and 0389.
