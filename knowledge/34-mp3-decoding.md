# MP3 decoding in integers

What [268-APP-0256](../issues-done/268-APP-0256-an-mp3-decoder.done) learned while writing `mind::mp3` (`libmind/src/mp3.rs`), its tables and its tests, and while adding MP3 to `play`.

## The tables, from two sources that agree

- **What is needed.** ISO/IEC 11172-3 Annex B gives:
  - the 29 Huffman tables of pairs, of which 4 and 14 are not used, 16 to 23 share one code and 24 to 31 another;
  - count1 table A;
  - the synthesis window D[i];
  - the scale factor bands.

  ISO/IEC 13818-3 adds the bands of the low rates.
- **Where they come from.** `scripts/mp3_tables.py` reads [minimp3](https://github.com/lieff/minimp3)'s `minimp3.h` (CC0 1.0) and [PDMP3](https://github.com/technosaurus/PDMP3)'s `pdmp3.c` (public domain), both fetched from `master` on 2026-12-23. It pins their SHA-256s, which [THIRD_PARTY.md](../THIRD_PARTY.md) lists, and writes `libmind/src/mp3_tables.rs`.
- **The two are coded differently**, so the agreement means something:
  - minimp3 holds the Huffman codes as multi-level lookup tables: a first level of 5 bits, then leaves `len << 8 | y << 4 | x` and pointers.
  - PDMP3 holds them as dist10's binary trees.

  The script walks both into (x, y, length, code) and refuses unless every pairs table, its linbits and count1 A are the same, and each code set is complete (Kraft sum 1). The longest code is 19 bits.
- **The window.**
  - PDMP3's D[i] are all multiples of 2^-16, so the table is exact as D × 65536 in an `i32` (from −74 992 to 75 038).
  - minimp3's own window values are a subset of |D|.
  - D has 511 symmetric pairs.
- **The bands.**
  - PDMP3 holds only the MPEG-1 rates' bands, and they match minimp3's.
  - The low rates' bands come from minimp3 alone. They are checked by the low-rate files, which decode to within 2.9 steps of FFmpeg (below).
  - At 12 kHz (MPEG 2.5), minimp3 and FFmpeg both use the 11.025 and 22.05 kHz table, not the 24 kHz one. Our 12 kHz file decodes to within 1.9 steps of FFmpeg with it.

## Arithmetic without a floating-point unit

Programs are soft-float, so `mind::mp3` decodes in integers.

**Formats:**
- the signal is Q26, saturated at ±8;
- coefficients are Q28;
- the synthesis buffer V is held in `i64`, as 32 products can exceed `i32`;
- the window is Q16;
- the output is 24-bit: a Q42 sum shifted right by 19, rounded.

Each stage's sum of products stays below 2^62.

**Tables computed when a file is opened:**
- **|n|^(4/3) for n ≤ 8206** (15 + 13 linbits): by an integer cube root of n⁴ · 2^k in `u128`, kept as a 30-bit mantissa and an exponent. 2^(q/4) uses four Q30 constants.
- **The cosines** of the IMDCTs (π·n/72 and π·n/24), of the synthesis matrix (π·n/64) and of the windows: by a Taylor series in Q60 on [0, π/4]. Each distinct angle is computed once: 320 values for 2 900 entries.
- **The alias butterflies** cs = 1/√(1+c²) and ca = c·cs, from the standard's c in ten-thousandths: by an integer square root.

**Measured (2026-12-23, x86-64, rustc 1.101.0-nightly 2026-10-01, `-O`):** the decoder decoded 30 s of 192 kbit/s stereo noise and tones in 0.14 s on this container's host, release build, set-up included. That is about 200 times real time. This was measured on the host, not in the OS.

## Compared with FFmpeg's decoder

**The test** (`tests/mp3_host.rs`):
- **The corpus** (`tests/data/mp3/make.sh`): FFmpeg 6.1.1's LAME 3.100 and shine encoders made ten files, at all nine rates:
  - MPEG-1 at 32, 44.1 and 48 kHz;
  - MPEG-2 at 16, 22.05 and 24 kHz;
  - MPEG 2.5 at 8, 11.025 and 12 kHz;
  - mono, stereo and joint stereo, CBR and VBR.

  The signal is tones with 3 to 4 ms noise bursts, which make LAME switch to short blocks.
- **The reference:** FFmpeg's floating-point decoder (`mp3float`) decoded each file into a 24-bit FLAC beside it, and the test reads it with `mind::flac`.
- **The size:** 0.25 to 0.5 s per file keeps the corpus to 412 KiB.

**FFmpeg's muxers:**
- FFmpeg's FLAC muxer writes 8 KiB of padding unless given `-metadata_header_padding 0`.
- `-fflags +bitexact` leaves out version strings, so the files can be made again.

**Results, in 24-bit steps:**

| File | RMS | Largest |
|---|---|---|
| m1_44k_joint_128 | 1.95 | 12 |
| m1_48k_stereo_vbr | 1.55 | 19 |
| m1_32k_mono_64 | 1.53 | 10 |
| shine_44k_stereo_128 | 2.31 | 11 |
| m2_22k_joint_64 | 2.89 | 16 |
| m2_24k_mono_vbr | 2.23 | 11 |
| m2_16k_stereo_32 | 1.67 | 8 |
| m25_8k_mono_16 | 2.37 | 10 |
| m25_11k_joint_32 | 2.11 | 11 |
| m25_12k_stereo_vbr | 1.86 | 9 |

- **Not conformance.** ISO/IEC 11172-4's "full accuracy" would allow an RMS of 2^-15/√12 of full scale (73.9 steps) and a largest of 2^-14 (512 steps), but against its own reference streams and output. Those were not used. FFmpeg's float decoder is a reference of our choosing, so these are measurements on a stated corpus, not compliance (MC-12.2).
- **What the corpus exercises,** counted from the side information by a scratch script:
  - block types 0 to 3;
  - scfsi;
  - count1 table B;
  - preflag (MPEG-1);
  - scalefac_scale;
  - mid/side stereo at every family's rates;
  - main_data_begin from 0 to the reservoir's reach.
- **What it does not exercise:**
  - **mixed blocks:** neither LAME nor shine writes them;
  - **intensity stereo:** neither writes it;
  - **the low rates' preflag** (scalefac_compress ≥ 500);
  - **free format.**

  The code for the first three follows the standard and minimp3. It is untested.
- **The tone's level.** LAME, as FFmpeg 6.1.1 drives it, gave a 0.5-amplitude sine at 0.950 of its level (peak 0.4751, −0.44 dB). FFmpeg's own decoder agrees with ours on this. The cause was not looked for.

## Where FFmpeg, minimp3 and the standard differ

From FFmpeg n6.1.1's `libavcodec/mpegaudiodec_template.c` (LGPL-2.1, read for facts; SHA-256 `1e82aad0…`):

- **Region boundaries with window switching** (`init_short_region`):
  - block type 2: 36 lines, or 72 at 8 kHz;
  - types 1 and 3: 36 lines for MPEG-1, 54 at the low rates, 108 at 8 kHz.

  This is `long_bound[8]` for types 1 and 3 and 3 × `short_bound[3]` for type 2.

  minimp3 counts 8 scale factor bands of the granule's own band table instead, which for a mixed block at the low rates crosses into its short bands. `mind::mp3` follows FFmpeg, its reference.
- **Mixed blocks:**
  - Both FFmpeg and minimp3 take 8 long bands (MPEG-1) or 6 (the low rates), then the short bands from the fourth.
  - At 8 kHz, those 6 long bands end at line 72. FFmpeg reorders the short part from 72, but transforms only 2 subbands as long. Its comment says "XXX: check for 8000 Hz", and it asks for a sample ("switch point in 8khz").
  - `mind::mp3` transforms the long part's 4 subbands as long, with alias reduction between them. This is a guess at the intent, and untested.
- **The low rates' illegal intensity position:**
  - The standard and minimp3 mark the largest value of a band's scale factor width as illegal.
  - FFmpeg takes positions of 16 and over as illegal (`sf_max = 16`).
  - `mind::mp3` follows the standard. Untested.
- **The gapless trim** (FFmpeg n6.1.1 `libavformat/mp3dec.c`, SHA-256 `a28e9424…`):
  - FFmpeg reads the 12-bit delay and padding at bytes 21 to 23 of the LAME tag when the tag's version string starts `LAME`, `Lavf` or `Lavc`.
  - It skips delay + 529 samples (528 + 1 is the decoder's own delay).
  - It ends at frames × samples per frame − padding + 529, but never past the decoded frames.
  - A shine file whose tag says 0 and 0 so plays frames × 1152 − 529 samples (10 991 of 11 520).
  - With no tag, nothing is trimmed: a stream rewritten without its Info frame gave all 24 192 samples of its 21 frames.

  `mind::mp3` gives the same `skip` and `total`, and the test checks them against FFmpeg's sample counts on every file.

## CRC, damage and seeking

- **The CRC.** CRC-16 with the polynomial 0x8005 from 0xFFFF, over the header's last two bytes and the side information.
  - **No encoder at hand writes it.** LAME as FFmpeg drives it has no such option.
  - **So the test makes a protected copy.** `-reservoir 0` gave main_data_begin 0 in every frame, so each frame's main data is in the frame itself. The test rewrites such a 128 kbit/s stream as 160 kbit/s frames with a CRC, the main data unchanged and zeros after it.
  - **FFmpeg confirmed the method.** With `-err_detect crccheck+explode` it decoded such a copy without an error, and reported "CRC mismatch" on one with a CRC changed.
  - **Our results.** `mind::mp3` decodes the copy to the same samples as the original. A wrong CRC makes that frame silence and counts it, and the next frame differs only by the overlap.
- **Damage.**
  - A frame that fails a check is silence and counted in `skipped`. Checks are the CRC, side information out of range, or more bits claimed than are there.
  - A granule whose Huffman codes or bit counts do not decode is silence and counted in `damaged`.
  - Bytes between frames are passed and counted in `junk`. The reservoir holds main data alone, so they change nothing else.
  - A scratch fuzz run on four corpus files found no panic, with overflow checks on (2026-12-23). It ran every third truncation, three bit changes at every byte, and 2 000 streams with up to 20 random bytes each: about 37 000 streams. The committed test runs a subset.
- **Seeking.**
  - The open-time walk over the frames counts them, for the exact length, and keeps every 8th frame's offset.
  - A seek decodes from at least 6 frames before its target, to fill the reservoir (511 bytes at most), the IMDCT's overlap and the synthesis filter.
  - The test finds the target frame's samples bit for bit equal to a decode from the start, on a 59-frame and an 18-frame file.

## Tags

- **ID3v2.2 to 2.4:** TIT2/TPE1/TALB (TT2/TP1/TAL in 2.2), in Latin-1, UTF-16 with a BOM, UTF-16BE or UTF-8. Unsynchronisation is undone, and compressed or encrypted frames are passed.
- **ID3v1 is read when ID3v2 has nothing.** FFmpeg wrote "Тон 440" into ID3v1's title as UTF-8 bytes, though ID3v1 is Latin-1. So a field that is valid UTF-8 is read as UTF-8, and anything else as Latin-1.
- **APE tags at the end are passed.** Covers (APIC) are not read yet.
