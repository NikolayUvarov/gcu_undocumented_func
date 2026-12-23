# 268-APP-0258 — `mind::opus`: an Opus decoder in integers, and `play` reads Ogg Opus

**Type:** tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-23) · **Blocked by:** — · **Roadmap:** G / [268](268-an-audio-player.md) · **Constitution:** MC-3.1, MC-11.4, MC-11.11, MC-12.2

## Problem

[268](268-an-audio-player.md)'s third step is Ogg Vorbis and Opus. Vorbis plays already ([268-APP-0257](../issues-done/268-APP-0257-an-ogg-vorbis-decoder.done)); an Ogg Opus file is refused.

**Why a port of the reference decoder.** The MP3 and Vorbis decoders are our own, from formulas. Opus is defined by its reference decoder's code (RFC 6716, section 6): SILK is specified to the bit, and CELT's bit allocation must take the same integer steps as the encoder's. That code has a fixed-point build, which suits soft-float programs, and is BSD-3-Clause.

## Plan

**`mind::opus` in libmind,** the fixed-point reference decoder of RFC 6716 in Rust, with RFC 8251's changes:
- the packet's frames, and packets of several streams;
- SILK, CELT and hybrid modes, the transitions between them, and the redundant CELT frames;
- lost packets concealed;
- output at 48 kHz, mono or stereo a stream;
- the tables copied from the RFC's source by `scripts/opus_tables.py`.

**`mind::opus::ogg` beside it,** our own, from RFC 7845, on `mind::ogg`:
- **The input:** the file's bytes and a memory quota (MC-11.4).
- **What it reads:** channel mappings 0 and 1 (up to 8 channels, in WAV's order), the pre-skip, the end the last granule position gives, the output gain, and TITLE, ARTIST and ALBUM.
- **Seeking:** from a page that begins at least 80 ms before the target.
- **Refused by name:** other channel mappings, damaged headers, a stream larger than its quota. Damage in the audio is concealed and counted, never a panic (MC-11.11).

**`play` reads Ogg Opus:** `.opus` files in a directory, and Opus in `.ogg` files.

## Acceptance criteria

- RFC 8251's twelve test vectors: every packet's final range matches, and each output passes `opus_compare`'s measure. Run by hand, since they are too large for the repository and carry no licence file.
- `tests/opus_host.rs` passes against libopus' output on a corpus of our own, with the differences stated as measurements, not as conformance (MC-12.2).
- `tests/play_host.rs` passes with Ogg Opus.
- `play` builds for x86-64 and AArch64, and `play_check` of the `audio` suite passes on x86-64 with the Ogg Opus heard.
- THIRD_PARTY.md records the source and its licence. `knowledge/` records what was learned. `docs/tools/README.md` and its Russian copy describe Ogg Opus in `play`.

## Progress

**2026-12-23,** on `claude/wizardly-franklin-kec1a9`: the decoder, the Ogg reader, `play`'s adapter, the host tests and the documents are written.
- **The vectors:** all twelve pass, with no final range wrong; the three SILK ones give the reference's bytes ([knowledge/36](../knowledge/36-opus-decoding.md)).
- **Host tests:** `tests/opus_host.rs` 9 pass, `tests/play_host.rs` 10 pass.
- **Left:** the full image and `play_check` in QEMU.

## Related

[268](268-an-audio-player.md), [268-APP-0257](../issues-done/268-APP-0257-an-ogg-vorbis-decoder.done) (`mind::ogg`, which this reads with), [knowledge/36](../knowledge/36-opus-decoding.md), [knowledge/28](../knowledge/28-video-and-sound-codecs-for-the-recorder.md) (codecs' licences and patents).
