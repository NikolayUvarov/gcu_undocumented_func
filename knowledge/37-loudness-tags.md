# Loudness tags: ReplayGain and R128

What [268-APP-0262](../issues-done/268-APP-0262-levels-from-the-tags.done) learned about the gains files carry in their tags, and what `play` does with them (`play/src/level.rs`).

## Sources

All were fetched on 2026-12-23.

- [RFC 7845](https://www.rfc-editor.org/rfc/rfc7845) section 5.2.1 (SHA-256 `c2e60415…`): the R128 tags of Ogg Opus.
- [loudgain's README](https://github.com/Moonbase59/loudgain) (`dc54519d…`, BSD-2-Clause): what a tagger writes, and how players differ.
- FFmpeg 6.1.1's `libavformat/replaygain.c` (`217dbfc5…`, LGPL-2.1-or-later): how the values are read there.
- **Not read:** the ReplayGain specifications themselves. Their wiki (wiki.hydrogenaud.io) refused the automated request with 403. What is said of ReplayGain below comes from the two sources above.

## Which tags

| Format | Where | Names | Value |
|---|---|---|---|
| FLAC, Ogg Vorbis | Vorbis comments | `REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_ALBUM_GAIN` | decimal dB with a unit after it: `-6.20 dB` |
| FLAC, Ogg Vorbis | Vorbis comments | `REPLAYGAIN_TRACK_PEAK`, `REPLAYGAIN_ALBUM_PEAK` | a decimal with 1.0 as full scale; a lossy file's may be over it |
| MP3 | ID3v2 `TXXX` (`TXX` in 2.2) with the name as its description | the same | the same |
| Ogg Opus | `OpusTags` comments | `R128_TRACK_GAIN`, `R128_ALBUM_GAIN` | a whole number of 1/256 dB, at most 6 characters, -32768 to 32767 |

- **The case of the names varies.** The specification wants capitals, but many taggers write MP3's in lower case (loudgain's README). They must be compared without case.
- **An Opus gain is added to the header's output gain,** never taken in its place (RFC 7845). An Opus file should carry no `REPLAYGAIN_*` tag, and there is no R128 peak: a lossy codec's peak depends on the decoder.
- **The two aim at different levels.** R128 aims at -23 LUFS, ReplayGain 2.0 at -18 LUFS. A player that uses both adds 5 dB to an R128 gain, or its Opus files play 5 dB quieter than the rest.

## What `play` does

- **No sample clips through a gain.** A gain is lowered until the peak fits under full scale. A file that states no peak is taken to reach it, so it is never made louder. A quiet Opus file therefore stays quiet: `R128_TRACK_GAIN=-573` asks for +2.8 dB in ReplayGain's terms, and `play` gives 0.0.
- **Tried on tags another program wrote:** FFmpeg 6.1.1 with `-metadata` wrote a gain and a peak into FLAC, Ogg Vorbis, and MP3 with ID3v2.3 and 2.4, and an R128 gain into Ogg Opus. Each was read as written.
- **Not read:** the gains in LAME's own tag and those in APEv2 tags, which some programs write to MP3 files. Such a file plays as it is.
