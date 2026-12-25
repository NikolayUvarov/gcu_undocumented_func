# Ogg Vorbis decoding in integers

What [268-APP-0257](../issues-done/268-APP-0257-an-ogg-vorbis-decoder.done) learned while writing `mind::ogg` (`libmind/src/ogg.rs`), `mind::vorbis` (`libmind/src/vorbis.rs`), its table and its tests, and while adding Ogg Vorbis to `play`.

## Sources

- **The specification.** [Vorbis I](https://xiph.org/vorbis/doc/Vorbis_I_spec.html), fetched on 2026-12-23 (SHA-256 `f0ffafdedc352d2a42674b01255793838a7ad6a8592db37ce3ef6df4cc8beb95`). Its notice: "Anyone may freely use and distribute the Ogg and Vorbis specification, whether in a private, public or corporate capacity."
  - The page is ISO-8859-1, not UTF-8: read as UTF-8 it fails to decode.
  - Its text wraps at arbitrary places, so section titles are found only after whitespace is collapsed.
- **Ogg:** RFC 3533.
- **FFmpeg 6.1.1**, for how a widely used decoder places a stream's start and end:
  - `libavformat/oggparsevorbis.c` (SHA-256 `0d45e189…`);
  - `libavformat/oggdec.c` (`c506c469…`);
  - `libavcodec/vorbisdec.c` (`990f7595…`).

  Only behaviour was read from them; no code is used.

## The one table

- **`floor1_inverse_dB_table`** (section 10.1) is the only table a Vorbis decoder needs that a stream does not carry. `scripts/vorbis_tables.py` takes its 256 values from the specification. It checks each against 10^((i − 255) · 35/1280), steps of 0.546875 dB: every value is within 1e-6. It writes each value's float32 exactly in Q48, from 29 976 700 (1.065e-7) to 2^48 (1.0).
- **Everything else** comes from the stream's setup header: codebooks, floors, residues, mappings, modes.

## Ogg

- **The page checksum** is CRC-32 with polynomial 0x04C11DB7, not reflected, initial value 0, no final XOR. It is computed over the whole page with its checksum field zeroed.
  - It covers the segment count at byte 26 as well. A first version that skipped that byte refused every page.
- **Packets** end at a lacing value below 255. A page's granule position belongs to the last packet that ends on it, and is −1 when none does.
- **What `mind::ogg` does with a broken stream:**
  - A page that fails its checksum is not a page: its bytes count as junk, and the next page's sequence number shows it lost.
  - A packet continued from a lost page is dropped.
  - A packet longer than 256 KiB is dropped and counted.
  - The comment header is the exception, in Ogg Opus too: it holds the cover as Base64 (`METADATA_BLOCK_PICTURE`), so it may be megabytes long. A bound on it refuses ordinary files, as ours did until [268-APP-0263](../issues-done/268-APP-0263-a-large-cover-in-an-ogg-file.done). It is read as its pages come, and only the start of each comment is held.
  - Pages of other streams (another serial number) are passed over.
- **A chained file** (RFC 3533 section 4) is whole streams one after another, as `cat a.ogg b.ogg` makes. [268-APP-0266](../issues-done/268-APP-0266-chained-ogg-files.done) plays all of them.
  - The RFC asks for a serial number of its own for each stream, but a file put together twice has one number twice. So a stream ends for `mind::ogg` at its last page or at the first beginning-of-stream page after a page that is not one, whichever comes first. Streams interleaved with each other have all their first pages at the start, so this does not cut them.
  - **FFmpeg 6.1.1** on two files put together, as 16-bit stereo:
    - two Ogg Opus files (0.3 and 0.4 s) give the sum of their lengths, as ours do;
    - two Ogg Vorbis files at 44.1 kHz give more than their sum: `ff44s.ogg` and `v44s_q3.ogg` (11 072 and 11 025 frames alone) 22 336 frames, 239 more; the other way round 23 121, 1024 more; `play_tone.ogg` twice 132 428, 128 more than twice 66 150. Why was not looked into. Ours gives the sum.
    - `ffprobe` tells the length of the last stream alone.

## Arithmetic without a floating-point unit

Programs are soft-float, so `mind::vorbis` decodes in integers.

**The formats:**
- **Residue values** are Q32 in `i64`, with saturating additions. In the corpus every codebook's minimum and delta are whole numbers (libvorbis 1.3.7 writes, for example, a minimum of −8379 and a delta of 931), so its values are too. Each book's values are kept as `i32` in Q32 shifted right by as much as its largest value needs.
- **The floor** is Q48 from the table. The product is (residue × floor) >> 48, saturated at ±256.0, which the specification's 48 × 24-bit dot product allows.
- **The inverse MDCT** is a DCT-IV through an FFT of a quarter of the block (n/4 points), with Q30 twiddles from a Taylor series in Q60 `i128`.
  - The derivation was checked in Python against a direct IMDCT, to an error of 1e-13 (a scratch script, not in the repository).
  - The sign and scale needed no correction: against FFmpeg's decoder the best gain is 1.0000 on every file.
- **The window** slope is sin(π/2 · sin²((i + ½)/len · π/2)) in Q30. Long blocks next to short ones use the short slope at n/4 ± bs0/4 and 3n/4 ± bs0/4.
- **The output** is overlapped in Q32, then rounded to 24 bits.
- **The channels** are given in WAV's order (front left, front right, centre, LFE, back, sides), moved from the specification's (section 4.3.9: for 5.1, front left, centre, front right, rear left, rear right, LFE). The 5.1 order is checked against FFmpeg's decoder; those of 3, 4, 5, 7 and 8 channels follow the specification's table and are untested.

**Memory** is taken from the caller's quota before any allocation (MC-11.4):
- the packet buffer;
- the codebooks' trees and values;
- per channel, the residue, tail and samples of a long block;
- the transforms;
- a seek point per page.

The corpus's streams take 364 950 to 789 644 bytes; the 5.1 stream takes the most.

## Where a stream starts and ends

- **The walk.** When a stream is opened, every audio packet's first two bytes are read: its mode gives its block size. Centres follow center(0) = 0 and center(i) = center(i − 1) + n(i − 1)/4 + n(i)/4, and packet i gives the samples from center(i − 1) to center(i).
- **The start.** It is placed by the first page that has a granule position and is not the last page: Δ = granule − centre of its last packet, and −Δ samples (when positive) are skipped.
- **The end.** The last granule position, less Δ, cuts the end.
- **Checked on the corpus:** every libvorbis length equals FFmpeg's, and a copy with every position moved by ±100 skips 100 samples or none, as it should (`tests/vorbis_host.rs`).
- **A stream whose audio is all on its last page** (FFmpeg's default 1 s pages hold any clip under about a second):
  - FFmpeg 6.1.1's demuxer then gives a length other than the last granule position says. With libvorbis 1.3.7:
    - a 0.3 s stereo clip at 44.1 kHz (blocks 256/2048, last position 13 230) gives 13 102 samples, the last 128 cut;
    - a 0.5 s mono clip at 8 kHz (blocks 512/512, last position 4 000) gives 4 096, nothing cut.

    FFmpeg's native decoder and its libvorbis decoder gave the same lengths, so the demuxer decides them.
  - `mind::vorbis` gives 13 230 and 4 000, what the positions say.
  - That is why the corpus is muxed in 100 ms pages (`-page_duration 100000`).
  - Why FFmpeg differs was not looked into further; its parser counts a first packet's duration in its own way (`oggparsevorbis.c`), which is a guess at the cause.
- **Seeking.** A seek point per page is the page's offset and the centre of the first packet that begins on it. To seek, decoding restarts at the page before the target and drops a packet continued from the page before it. The first packet decoded only fills the overlap, so the samples from its centre on are those of decoding from the start. The test checks this bit for bit every 397 samples.

## Compared with FFmpeg's decoder

**The corpus** (`tests/data/vorbis/make.sh`):
- **Ten files** of libvorbis 1.3.7 (Ubuntu's `libvorbis0a 1.3.7-1build3`) as FFmpeg 6.1.1 drives it:
  - 8 to 96 kHz;
  - mono, stereo and 5.1;
  - quality −1 to 10, and one managed 32 kbit/s file.
- **The signal** is tones with 3 to 4 ms noise bursts, which make libvorbis switch to short blocks.
- **The reference:** FFmpeg's floating-point decoder (`vorbis`) decoded each file into a 24-bit FLAC, read by the test with `mind::flac`.
- **The size:** 0.15 to 0.5 s per file keeps the corpus near 400 KiB.

**Results, in 24-bit steps:** every file has an RMS difference of 0.63 to 0.66 and a largest of 2. Part of that is FFmpeg's own conversion of its floats to the reference's 24 bits.

| File | Rate | Channels | Blocks | Largest |
|---|---|---|---|---|
| v44s_q3 | 44.1 kHz | 2 | 256/2048 | 2 |
| v48s_q10 | 48 kHz | 2 | 256/2048 | 2 |
| v44m_qm1 | 44.1 kHz | 1 | 256/2048 | 2 |
| v8m_q0 | 8 kHz | 1 | 512/512 | 2 |
| v11s_q2 | 11.025 kHz | 2 | 512/512 | 2 |
| v16s_32k | 16 kHz | 2 | 1024/1024 | 2 |
| v22s_q5 | 22.05 kHz | 2 | 512/1024 | 2 |
| v32m_q4 | 32 kHz | 1 | 256/2048 | 2 |
| v96s_q6 | 96 kHz | 2 | 256/2048 | 2 |
| v48_51_q4 | 48 kHz | 6 | 256/2048 | 2 |

These are measurements on this corpus, not a conformance claim (MC-12.2).

**What libvorbis 1.3.7 writes** (read from the setup headers with a scratch parser):
- residue type 2 for stereo, type 1 for mono;
- codewords up to 23 bits;
- up to 60 710 VQ values in one setup.

Its 5.1 setup has:
- two submaps: the LFE on the second, with a floor of no partitions and a type 1 residue that ends at 12;
- four coupling steps: (0,2), (3,4), (0,1), (0,3).

**FFmpeg's own Vorbis encoder** (`-c:a vorbis -strict -2`):
- It takes stereo only (mono fails with "only supports 2 channels") and writes only 2048-sample blocks.
- Its stream's last position is 11 072 for an 11 025-sample input.
- On its streams, **FFmpeg's decoder and libvorbis' disagree**:
  - the left channels match, to an RMS difference of 0.4 steps of 24 bits;
  - the right channels have the same level (RMS 1 881 465 against 1 881 700) but a different waveform: their RMS difference is 2 180 791.
- `mind::vorbis` matches libvorbis' decoder: RMS 0.04 and largest 1 in 16-bit steps, after FFmpeg's libvorbis wrapper's scaling by 32 767 and truncation. The test keeps libvorbis' 16-bit output as that file's reference.
- Which side the error is on in FFmpeg's decoder was not found. libvorbis is Xiph's reference implementation.

## Damage

- **The host tests** cut each of three files short every 113 bytes. They also change bytes every 17 bytes over the headers and every 41 over the audio, with the page's checksum made right so that the damage reaches the decoder, then decode and seek. Overflow checks are on, and there is no panic.
- **A scratch fuzz run** (2026-12-23, x86-64 host, `-C opt-level=2 -C overflow-checks=on`):
  - 100 000 rounds over eight corpus files;
  - each round changes 1 to 8 bytes (three in four in the audio pages) and remakes the checksums in three rounds of four;
  - one in eight rounds uses a random quota.

  70 368 of the changed streams opened, and 1 018 892 blocks were decoded, with no panic. This is a test run, not a proof (MC-12.2).
- **Refused with their names:**
  - Ogg Opus (an `OpusHead` first packet);
  - other Ogg codecs, such as Ogg FLAC;
  - floors of type 0, which no encoder since Vorbis 1.0 writes; the test makes one by changing tagged.ogg's first floor type, at bit 24 722 of its setup header;
  - a later Vorbis version;
  - a stream that needs more memory than the quota.
