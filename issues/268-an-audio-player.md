# 268 — An audio player: MP3 and the current formats

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (planned, 2026-12-13) · **Blocked by:** — in QEMU (AC97 and HDA in `audio_gw`); real machines as [551](551-sound-on-pcs.md) (`DRV`) brings their sound; Bluetooth headphones through [700](700-bluetooth.md) (`BLT`) · **Roadmap:** track G (user services: audio) · **Constitution:** MC-3.1, MC-5.1, MC-11.3, MC-11.4, MC-11.11, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-12-13, at the maintainer's request: an application that plays audio, MP3 and other current formats.

## Problem

**MIND Core has sound but no player.**
- `audio_gw` (`audio.wit`) plays 16-bit stereo PCM at 48 kHz.
- `beep` plays tones and `tts` speaks.
- `listen --wav FILE` converts one WAV to 16 kHz mono and plays it once, as a test of the voice front end, not as music.

**What a player needs and is missing:**
- decoders for the formats music comes in;
- a resampler to 48 kHz at music's quality;
- a playlist, and seeking;
- the tags: title, artist, album, cover;
- a screen.

## Plan

**One program, `play`.**
- **How it runs:**
  - `play <file or directory>...` in the console, a line with the time and keys;
  - a `wm` window with the playlist;
  - started from `fm` with Enter on a sound file.
- **What it gets:** the files through its VFS scope alone, read-only (MC-3.1), and its own `audio_gw` client.

**The decoders are adapters.**
- **What a decoder gets:** the bytes of one file and a memory quota (MC-11.4). It returns PCM and the tags.
- **What a decoder never gets:** a file system, the network or a device.
- **Malformed frames** are skipped and counted, never crash or overrun the quota (MC-11.11).

**The formats, in order of how free and how common they are:**
1. **WAV** (PCM and IEEE float, 8 to 32 bits, any rate, mono to 7.1 mixed down), from `mind::voice`'s parser, and **FLAC** (lossless, RFC 9639).
2. **MP3** (MPEG-1 and 2 Layer III, with ID3v1 and ID3v2 tags and covers). Its patents have expired.
3. **Ogg Vorbis** and **Opus** (RFC 6716, in Ogg, RFC 7845). Both are royalty-free.
4. **AAC-LC** in MP4 and M4A, and **ALAC**, after a check of their licences and patents, recorded in the issue before any code.

Each decoder is our own `no_std` code, tested on the host bit for bit, or within the format's stated tolerance, against the reference decoder's output. Third-party code is used only where it is cleaner to take, with its source and licence recorded in THIRD_PARTY.md.

**Playback:**
- each file's rate changed to 48 kHz by a polyphase filter of music's quality (`mind::voice`'s resampler is built for speech at 16 kHz);
- gapless from track to track where the format says where the gap is;
- the volume through `audio.wit`'s levels;
- ReplayGain from the tags, off by default.

**The player:**
- play, pause, stop, the next and the previous, seeking by keys and the mouse;
- repeat one or all, shuffle;
- a playlist of files and directories, saved as M3U8 in `play`'s own directory, `system/own/play/`;
- the place in the last playlist kept across restarts;
- the tags and the cover (PNG or JPEG) in the window.

**Later, each its own task when wanted:**
- media keys from a keyboard and headphones;
- a library of the music on a disk, by artist and album, from the store's index;
- streams over HTTP (radio) through the network broker's grant;
- playing on while `wm` locks the screen.

**Budgets:**
- **Real time:** decoding runs ahead of playback by a bounded buffer, at most 0.5 s. An underrun is counted and reported, never hidden.
- **Memory:** the player's memory is its own quota (MC-5.1).

## Acceptance criteria

- **Host tests for each decoder** on a stated corpus:
  - the formats' conformance streams where they are published (for example FLAC's test files, Opus's test vectors), and files of our own making;
  - the output compared with the reference decoder's;
  - malformed files skipped or refused, with no crash and no overrun;
  - the resampler's response measured: passband flat to 20 kHz within 0.1 dB, the stopband stated.
- **A QEMU suite `play`:**
  - a WAV, a FLAC, an MP3, an Ogg Vorbis and an Opus file of the same tone;
  - each played through AC97 and HDA;
  - QEMU's captured output compared with the expected tone.
- **On a real machine** (MC-12.1), as 551 brings its sound: music played on the MacBook Pro or the Ryzen, with the underruns counted.
- **Docs:** a section in `docs/tools/README.md` and `README_RU.md`, and `play --help`.

## Progress

- **2026-12-23, the FLAC decoder:** [268-APP-0253](../issues-done/268-APP-0253-a-flac-decoder.done), `mind::flac`, done with host tests on an FFmpeg-made corpus checked by each file's STREAMINFO MD5.
- **2026-12-23, the resampler:** [268-APP-0254](../issues-done/268-APP-0254-a-music-resampler.done), `mind::resample`, any rate to 48 kHz in integers, flat to 20 kHz within 0.00006 dB, images and aliases 106 dB down or more, measured on the host. Next: `play` with WAV and FLAC, and its QEMU suite.
- **2026-12-23, the player:** [268-APP-0255](../issues-done/268-APP-0255-play-wav-and-flac.done), `play`, on a screen of its own or in a `wm` window (a console program gets no keys). It reads WAV and FLAC, mixes 1 to 8 channels to stereo, resamples to the gateway's rate and takes Space, ← →, N, P and Q. The `audio` suite heard each file's pitch, side, level and length and the keys, on AC'97 and HD Audio in QEMU. Next: the mouse, `fm`'s Enter, playlists, gapless playback.
- **2026-12-23, MP3:** [268-APP-0256](../issues-done/268-APP-0256-an-mp3-decoder.done), `mind::mp3`, decodes MPEG-1, 2 and 2.5 Layer III in integers. It handles the reservoir, CRC, the gapless trim, ID3 tags and seeking, and `play` reads MP3 with it. On the host it comes within 2.9 RMS and 19 largest 24-bit steps of FFmpeg's decoder on files of all nine rates ([knowledge/34](../knowledge/34-mp3-decoding.md)). The `audio` suite heard an MP3 beside the FLAC and WAVs. Untested: mixed blocks and intensity stereo, which no encoder at hand writes. Next: Ogg Vorbis and Opus; MP3's covers.
- **2026-12-23, Ogg Vorbis:** [268-APP-0257](../issues-done/268-APP-0257-an-ogg-vorbis-decoder.done), `mind::ogg` and `mind::vorbis`, decode Ogg Vorbis in integers: floor 1, residues 0 to 2, coupling, the trim its granule positions give, comments and seeking. `play` reads Ogg Vorbis with them. On the host they come within 0.66 RMS and 2 largest 24-bit steps of FFmpeg's decoder on libvorbis' files from 8 to 96 kHz, mono to 5.1 ([knowledge/35](../knowledge/35-vorbis-decoding.md)). The `audio` suite heard an Ogg Vorbis beside the other formats. Not read: floor 0 and chained streams.
- **2026-12-23, Ogg Opus:** [268-APP-0258](../issues-done/268-APP-0258-an-opus-decoder.done), `mind::opus`, a port of RFC 6716's reference decoder with RFC 8251's changes, and our own Ogg Opus reader. `play` reads Ogg Opus with them. RFC 8251's twelve test vectors pass, run by hand, the SILK ones to the byte; on files of libopus the SILK samples are the same and CELT's within 18 steps of 16 bits ([knowledge/36](../knowledge/36-opus-decoding.md)). The `audio` suite heard an Ogg Opus beside the other formats. That completes the plan's first three groups of formats. Next: the player's own parts (the mouse, `fm`'s Enter, playlists, gapless playback); AAC and ALAC wait for the check of their licences and patents.
- **2026-12-23, the list and the mouse:** [268-APP-0259](../issues-done/268-APP-0259-play-lists-mouse-and-fm.done). `play` repeats the list or a file, shuffles, reads M3U8 playlists from their own directory and takes presses on the bar, the list and the bottom line; Enter in `fm` plays a sound or a playlist. The plan's `data/apps/play/` is closed to programs: a playlist and the last place go to `play`'s own directory, `system/own/play/` (000-KRN-0170).
- **2026-12-23, what it keeps:** [268-APP-0260](../issues-done/268-APP-0260-play-keeps-lists-and-the-place.done). `play` alone goes on with the last list from the file and the second it stopped at; K keeps a list under a name, L picks one to play or remove, and `play @NAME` plays one.
- **2026-12-23, no gaps:** [268-APP-0261](../issues-done/268-APP-0261-play-without-gaps.done). The next file is read before the one playing ends, and files of one rate go through one resampler. In QEMU's capture a tone cut in two files kept its phase over the join.
- **2026-12-23, levels:** [268-APP-0262](../issues-done/268-APP-0262-levels-from-the-tags.done). G evens files out by ReplayGain's or R128's tags, by track or by album, never into clipping ([knowledge/37](../knowledge/37-loudness-tags.md)).
- **2026-12-23, a fault found:** [268-APP-0263](../issues-done/268-APP-0263-a-large-cover-in-an-ogg-file.done). Ogg files with a cover over about 190 KB in their comments were refused as damaged; they play now.
- **2026-12-23, covers:** [268-APP-0264](../issues-done/268-APP-0264-the-cover-on-plays-screen.done) and [268-APP-0265](../issues-done/268-APP-0265-progressive-jpeg-covers.done). The cover in a file's tags shows on the screen in quarter blocks, of a progressive JPEG the small picture it begins with ([knowledge/38](../knowledge/38-covers-in-sound-files.md)).
- **2026-12-23, chained Ogg files:** [268-APP-0266](../issues-done/268-APP-0266-chained-ogg-files.done). Streams one after another in a file play as one, each with its own title, level and cover.
- **2026-12-23, Apple Lossless:** [268-APP-0267](../issues-done/268-APP-0267-apple-lossless-in-mp4.done). `play` reads `.m4a` files with Apple Lossless, sample for sample, by a port of Apple's own decoder ([knowledge/39](../knowledge/39-apple-lossless-in-mp4.md)). Two faults found by the suites are gone: a sound's start left gaps on a busy machine ([268-APP-0268](../issues-done/268-APP-0268-a-sounds-start-holds-out-longer.done)), and `play` started from `wm`'s menu with nothing to play showed no window ([268-APP-0269](../issues-done/268-APP-0269-play-from-the-menu-shows-a-window.done)). AAC waits for the maintainer's answer on patents ([issues-human §26](../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question)), and the player on a real machine for 551.
- **2026-12-31, the speed:** [268-APP-0403](../issues-done/268-APP-0403-play-faster-and-slower.done). `]` and `[` play from half to twice as fast at the same pitch, over the files of a list, and `play` alone goes on with it.

## Related

[551](551-sound-on-pcs.md) (sound on real PCs), [700](700-bluetooth.md) (Bluetooth audio), [269](269-a-voice-recorder.md) (the voice recorder), [267](267-camera-and-gallery.md) (sound in videos), `docs/voice/README.md` (`mind::voice`'s WAV parser and resampler).
