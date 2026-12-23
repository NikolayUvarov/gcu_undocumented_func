# FLAC: what our decoder rests on, and FFmpeg's encoder as a test source

What [268-APP-0253](../issues-done/268-APP-0253-a-flac-decoder.done) used and found while writing `mind::flac` (`libmind/src/flac.rs`) and its corpus (`tests/data/flac/`).

## The format's source

- **RFC 9639**, *Free Lossless Audio Codec (FLAC)* (IETF, 2024), is the specification the decoder follows. No other decoder's code was read or taken.
- **What the decoder relies on from it:**
  - STREAMINFO is the first metadata block. It names the smallest and largest block (16 to 65 535 samples), the rate, 1 to 8 channels, 4 to 32 bits a sample, and the MD5 of the unencoded samples.
  - That MD5 is taken over the samples interleaved, little-endian, each in whole bytes of its width. A decoder's output can therefore be checked against the encoder's input without a reference decoder.
  - A frame has two checks: its header's CRC-8 (polynomial 0x07) and the whole frame's CRC-16 (polynomial 0x8005). A frame that fails either is not used.
  - The side channel of a stereo frame is one bit wider than the samples. At 32 bits it needs 33, so the decoder predicts in 64-bit integers.
  - An LPC subframe's shift is a 5-bit signed field. A negative shift is refused.
  - Residuals are Rice-coded. A residual that does not fit 32 signed bits is refused, so the decoder limits each quotient's run of zeros by the parameter.

## FFmpeg 6.1.1's FLAC encoder (`ffmpeg 6.1.1-3ubuntu5`, this track's container, x86-64)

- **The files are reproducible.** `aevalsrc`'s `random()` is seeded the same each run, so `tests/data/flac/make.sh` made the same bytes twice (checked with `cmp`).
- **What its options produce:**
  - `-sample_fmt s16` gives 16 bits. Without it, a floating-point source (`aevalsrc`) is encoded at 24 bits.
  - 32 bits needs `-sample_fmt s32 -bits_per_raw_sample 32 -strict experimental`.
  - It uses fixed blocking (one block size, the last block shorter). Its frames write their rate code (12 kHz as the 8-bit kHz code, 11 025 Hz as the 16-bit Hz code) and their block size code.
  - It finds wasted bits: an 8-bit source encoded at 16 bits.
  - `-ch_mode` forces each stereo mode, and `-lpc_type fixed` or `none` limits the predictors.
- **The cover's type is 0 ("other") unless the picture stream is commented.** With `-metadata:s:v comment="Cover (front)"` it is 3, the front cover.
- **FFmpeg's decoder agrees.** For the five 16-bit files checked, `ffmpeg -i FILE -map 0:a -f md5 -` gave the same hash as STREAMINFO.

## How the decoder measured

- **Speed.** A minute of 16-bit stereo at 44.1 kHz with noise (4.97 MB of FLAC) decoded in 0.110 s, about 548 times real time. The decoder was built with `rustc -O` for the host, in this track's container (x86-64). FFmpeg took 0.092 s for the same file. Nothing was measured on a board.
- **Host tests** (`tests/flac_host.rs`, 2026-12-23): 10 pass with the debug assertions on. They cover:
  - all 13 files of the corpus;
  - every truncation of one file;
  - 1500 streams with one to eight random bytes changed.

  These are tests, not a proof of the decoder's safety (MC-12.2).
