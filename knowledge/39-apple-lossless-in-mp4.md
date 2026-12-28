# Apple Lossless in MP4

What [268-APP-0267](../issues-done/268-APP-0267-apple-lossless-in-mp4.done) learned while writing `mind::mp4` (`libmind/src/mp4.rs`), `mind::alac` (`libmind/src/alac.rs`) and their tests. FFmpeg is 6.1.1 (Ubuntu's `6.1.1-3ubuntu5`) throughout.

## Sources

All were fetched on 2026-12-23.

- **The codec:** Apple's [alac](https://github.com/macosforge/alac), Apache-2.0 (`ALACDecoder.cpp` SHA-256 `b071c3a8…`, `ag_dec.c` `622d7551…`, `dp_dec.c` `1f8e8b25…`, `matrix_dec.c` `ae9dd8ab…`). There is no written specification of the packets: the code is it. It was read and ported, not compiled or run here.
- **Its set-up and its place in MP4:** `ALACMagicCookieDescription.txt` in the same repository (`5a554ec6…`).
- **The file:** Apple's [QuickTime File Format](https://developer.apple.com/documentation/quicktime-file-format). The page itself is empty without JavaScript, but its text is served as JSON under `https://developer.apple.com/tutorials/data/documentation/quicktime-file-format/<page>.json`. ISO/IEC 14496-12 and 14496-14, which define MP4, are paid texts and were not read.
- **iTunes's tags:** no official description was found. What is below was seen in files FFmpeg writes, and the free-form tag `----` was only read back from files made by `tests/data/alac/make.py`, not from iTunes.

## A packet

A packet is a run of elements, each with a 3-bit kind: 0 one channel, 1 a pair, 3 the LFE, 4 data, 6 filling, 7 the end. A sound element has 4 bits of instance, 12 zero bits, a flag that it holds fewer frames than the set-up says (then a 32-bit count follows), 2 bits for how many low bytes of each sample are stored apart, and a flag that the samples are stored as they are. Otherwise, for each channel, come the predictor's shift and weights, then the low bytes of all samples, then the residuals in an adaptive Golomb code.

**Easy to get wrong**, each found while the tests were written or by reading the C:
- An order of 31 means the plain difference of samples, yet its 31 weights are still in the stream and must be read.
- The predictor's sum is a 32-bit number in Apple's decoder and in FFmpeg's, and it does wrap: a loud file of 32 bits with 8 stored apart, written with a sum that did not wrap, was decoded wrongly by FFmpeg until its writer wrapped too.
- The low bytes come before the residuals: the reader needs two places in the packet.
- The weights move with each sample towards a smaller residual, from the oldest sample to the newest, and the walk stops when the residual is used up.
- A pair of 32-bit channels with no low bytes apart would need 33 bits a value. Apple's C shifts by more than its type has there. `mind::alac` treats such a packet as damaged.

**Lengths.** Only the last packet of the files seen here holds fewer frames. `mind::alac` takes the shorter of what the time table and the packet's header say.

## Channel orders

ALAC puts the centre first and the LFE last (`ALACAudioTypes.h`), WAV and FLAC do not:

| Channels | As stored |
|---|---|
| 3 | C L R |
| 4 | C L R Cs |
| 5 | C L R Ls Rs |
| 6 | C L R Ls Rs LFE |
| 7 | C L R Ls Rs Cs LFE |
| 8 | C Lc Rc L R Ls Rs LFE |

Four channels have one behind, where WAV's and Vorbis's four have two, so they need a mixdown of their own.

## FFmpeg beside Apple's code

- **Its encoder** makes 16 and 24 bits (`s16p`, `s32p`), never 20 or 32, and no packets with data or filling. `make.py` writes those, and FFmpeg's decoder gives the same samples for all of them but the next two.
- **Its decoder** answers `Not yet implemented` to data and filling elements, which Apple's skips.
- **The stereo weight** is a signed byte in Apple's code, and a file made here with −2 was decoded otherwise by FFmpeg. Whether any encoder writes a negative one was not looked for.
- **6.1** comes out of FFmpeg with the back centre last (`6.1(back)`); WAV's order has it before the sides.
- In a script, `ffmpeg` in a `while read` loop eats the loop's input. `-nostdin` stops that; without it the second file of `make.sh` failed for no visible reason.

## The file

- The sound's description is `moov/trak/mdia/minf/stbl/stsd`, 36 bytes and then the set-up in an `alac` atom. In a QuickTime file (`.mov`) the description is of version 1: 16 bytes more, and the set-up inside a `wave` atom.
- A packet's place needs four tables: `stsc` (packets in each chunk), `stco` or `co64` (where each chunk is), `stsz` (sizes) and `stts` (lengths). Walking all of them from the start for a seek is cheap: an hour at 44.1 kHz is 38 760 packets of 4096 frames.
- `meta` has 4 bytes of version and flags before its atoms in MP4 and none in QuickTime.

## Results

- 15 files (`tests/data/alac`), of 16, 20, 24 and 32 bits and 1 to 8 channels, give the samples that were encoded, bit for bit (`tests/alac_host.rs`, x86-64 host).
- Five minutes of 16-bit stereo at 44.1 kHz (34.5 MB, tones with noise) decode in 1.05 s on this container's x86-64 CPU, writing them out included.

## Not checked

- Files from iTunes, Apple Music or `afconvert`: none was at hand.
- Edit lists, which `mind::mp4` does not follow.
