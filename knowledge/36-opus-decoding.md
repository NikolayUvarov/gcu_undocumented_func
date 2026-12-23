# Opus decoding in integers

What [268-APP-0258](../issues-done/268-APP-0258-an-opus-decoder.done) learned while writing `mind::opus` (`libmind/src/opus*.rs`), its Ogg reader `mind::opus::ogg` and their tests, and while adding Ogg Opus to `play`.

## Sources

All were fetched on 2026-12-23.

- **The codec:** [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716) (SHA-256 `41caac52…`). Its Appendix A carries the reference implementation's source, BSD-3-Clause. Section 6 defines conformance by that code, which takes precedence over the text.
- **Its corrections:** [RFC 8251](https://www.rfc-editor.org/rfc/rfc8251) (`86abdb8c…`).
- **The container:** [RFC 7845](https://www.rfc-editor.org/rfc/rfc7845) (`c2e60415…`), Ogg Opus.
- **The test vectors:** `opus_testvectors-rfc8251.tar.gz` from opus-codec.org (`6b26a22f…`), 74.6 MB. The archive has no licence file, so nothing of it is in the repository.

The reference C code was read and ported, not compiled or run here.

## Why a port, not our own code

`mind::mp3` and `mind::vorbis` are our own, because their formats are specified by formulas. Opus is not: SILK's output is specified to the bit by integer code, and CELT's bit allocation must follow the encoder's integer steps exactly or the rest of the packet is misread. So the fixed-point build of the reference decoder was ported to Rust, with its licence recorded in THIRD_PARTY.md. Being integer already, it suits programs built soft-float.

## RFC 8251's changes that touch a decoder

- The stereo prediction state is cleared when SILK's decoder is reset.
- Padding of 255 adds 254 bytes and goes on, counted inside the loop.
- The resampler's history is 16-bit.
- `LPC_inverse_pred_gain` refuses a filter whose intermediate value leaves 32 bits.
- The fallback of `NLSF_stabilize` adds with saturation.
- CELT's band energy is capped, and hybrid frames' first band folds differently.
- **Phase inversion** (its section 10) is optional. The vectors come with two references: `NN.dec` with CELT's 180° stereo inversion, `NNm.dec` without. Matching either is enough; `mind::opus` keeps the inversion.

## The test vectors

Run by hand on 2026-12-23 (x86-64 host, a scratch harness around `libmind/src/opus.rs`), decoded to 48 kHz stereo. Quality is the measure of the RFC's `opus_compare`, ported to Rust: 0 % is the passing threshold, 100 % is no error.

| Vector | Modes | Packets | Final ranges wrong | Quality against `NN.dec` |
|---|---|---|---|---|
| 01 | CELT | 2147 | 0 | 98.6 % |
| 02 | SILK, narrow band | 1185 | 0 | 100 %, the same bytes |
| 03 | SILK, medium band | 998 | 0 | 100 %, the same bytes |
| 04 | SILK, wide band | 1265 | 0 | 100 %, the same bytes |
| 05 | hybrid | 2037 | 0 | 72.4 % |
| 06 | hybrid | 1876 | 0 | 82.5 % |
| 07 | CELT | 4186 | 0 | 93.7 % |
| 08 | CELT, 2 SILK packets | 1247 | 0 | 96.6 % |
| 09 | CELT, 2 SILK packets | 1337 | 0 | 95.7 % |
| 10 | mixed | 1912 | 0 | 98.1 % |
| 11 | CELT | 553 | 0 | 98.5 % |
| 12 | mixed | 1332 | 0 | 97.5 % |

- **What this covers:** section 6's two measures, the output's quality and the range decoder's final state, for stereo output at 48 kHz. It is not a claim of conformance (MC-12.2).
- **What it does not:**
  - mono output from these vectors was not compared, since both references are stereo;
  - the measure was our port of `opus_compare`, not the RFC's program;
  - the vectors are not in the test suite, so a later change is not checked against them. `tests/opus_host.rs` checks the corpus below.
- **The CELT difference** is small (vector 01: at most 10 steps of 16 bits, 69 dB signal to noise). SILK, which is integer in every build, is exact, so the references were probably made by a floating-point build. That is a guess: the archive does not say.

## Compared with libopus on Ogg Opus files

**The corpus** (`tests/data/opus/make.sh`): six files of FFmpeg 6.1.1's libopus (1.4), each with libopus' own output through FFmpeg as a 16-bit FLAC.

| File | What | Largest difference, 16-bit steps |
|---|---|---|
| silk8m | SILK, 8 kHz mono | 0 |
| silk16m_60ms | SILK, 16 kHz mono, 60 ms frames | 0 |
| hybrid48s | hybrid, stereo | 1 |
| celt48s | CELT, stereo, 20 ms | 11 |
| celt48s_2ms5 | CELT, stereo, 2.5 ms | 16 |
| surround51 | CELT, 5.1, four streams | 18 |

Every length equals FFmpeg's. These are measurements on this corpus, not a conformance claim (MC-12.2).

**A reference that clips misleads.** A first corpus peaked above full scale, and its CELT files differed by up to 765 steps. Every large difference lay in a half-wave that clipped; elsewhere the two agreed as above. libopus's floating-point build bends such peaks (`opus_pcm_soft_clip`, which RFC 6716's code does not have), while the integer decoder cuts them. That this is the cause is a guess, from where the differences lie. The corpus was made again below full scale.

## Seeking

- **RFC 7845 section 4.6** advises decoding from at least 80 ms before the target, so that the output is right when the target is reached. `mind::opus::ogg` restarts at the last page that begins at or before that point, with the decoder reset.
- **80 ms does not settle a decoder started inside a sound:**
  - **SILK** predicts a voiced stretch from its own past output, which is silence after a reset. In `silk16m_60ms.opus` the difference from decoding the whole file reached 9010 steps, and became 0 after the voice's next pause.
  - **CELT** predicts each band's energy from the frame before. In `surround51.opus`, 4 500 samples after the restart, it still differed by up to 4569 steps. In `celt48s.opus`, 180 ms after the restart, by 27.
- **libopus does the same.** A copy of each file cut to start at the page our seek restarts from, decoded by libopus through FFmpeg, gives what our seek gives: the same samples for SILK, within 6 steps for the 5.1 file. So this belongs to the format, not to our reset.

## Two reads out of bounds that C hides

Fuzzing with Rust's bounds and overflow checks on found two places where the port, line for line, panicked:
- **`comb_filter` in CELT's concealment** is called with a pitch period of 0 when no postfilter was ever on. It then reads two samples past its history. In C the read is harmless, since the gain is 0; the port raises the period to the shortest one (15), as the ordinary path does before its call.
- **The concealment's excitation offset** goes below zero while offset + i stays in range. C's `int` allows it; the port's `usize` did not, and is now signed.

Neither changed any output: seven of the vectors (01, 05, 06, 07, 09, 10, 12) decoded to the same bytes before and after, and all twelve pass on the final code.

**The fuzz run after the fixes** (2026-12-23, x86-64 host, a scratch harness): 30 000 decoders were each given 40 packets of the vectors, most of them changed (random bytes, flipped bits, cut short, another first byte) and some lost. 970 344 decoded, 229 656 were refused, with no panic. This is a test run, not a proof (MC-12.2).

## Ogg Opus

- **Positions** count 48 kHz samples whatever the input's rate, pre-skip included.
- **Mapping family 0** is mono or stereo in one stream. **Family 1** is up to 8 channels in Vorbis's order, which is moved to WAV's; 5.1 was checked against FFmpeg, 3, 4, 5, 7 and 8 channels follow the table and are untested. Other families are refused.
- **In a packet of several streams** every stream but the last carries its own length (RFC 6716's Appendix B).
- **The output gain** is applied to the 16-bit samples as a Q32 factor, giving 24 bits. The other gains, R128 tags, are not read.
- **Memory:** the corpus's streams take 335 072 to 506 296 bytes of the quota, the 5.1 stream the most.
- **FFmpeg's bit rate is a target.** Asked for 96 kbit/s, libopus wrote play's 1.5 s test tone at 152 kbit/s, which is what `play` shows. The shown rate is the audio pages' bytes over the length.
- **A pure tone keeps its level:** 550 Hz at half scale decodes at 1.0003 of it.
- **The size:** `play.elf` for x86-64 grew from 400 568 to 593 544 bytes with the codec and its tables.
