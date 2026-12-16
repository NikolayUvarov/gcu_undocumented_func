# 205-APP-0196 — The recorder's media path: what MIND Core has for JPEG, H.264, H.265, AAC and MP4, and the first path that works

**Type:** tools (`libmind/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 native recorder integration checks", 2026-12-14, third point) · **Roadmap:** G, H / 205 · **Constitution:** MC-11.3, MC-11.5, MC-12.1, MC-12.3

## Problem

A native recorder cannot assume a Linux FFmpeg process. It needs to know, format by format, what exists natively:

- for pictures: frames with masked areas, captions, a JPEG still;
- for video: H.264 or H.265, or Motion JPEG today;
- for sound: PCM with its timing, AAC;
- for files: a segment index, seeking and export, in AVI or MP4.

`libmind` has today a JPEG encoder and decoder (`jpeg.rs`, `jpegdec.rs`), an AVI writer of Motion JPEG (`avi.rs`, used by `record` and `camera`), PNG and BMP, and the audio gateway's 48 kHz PCM client (`audio.rs`). There is no H.264, H.265, AAC or MP4, and no hardware codec path. Nobody has written this down for the recorder's team.

## Plan

1. **The table, per format:** present (where, with what bounds and tests), a gap (whose: APP for a software codec or container, DRV for a hardware codec, STO for the durable target), or out of scope for now.
2. **The first usable path,** with what is present: Motion JPEG in AVI with PCM, a segment index written as it records and repaired after a cut, seeking by the index, and export by copying segments.
   - Masked areas and captions are drawn into the frame before it is encoded.
   - Timing: each frame's and each sound block's time from one monotonic clock, so drift can be measured.
3. **A check on independent equipment:** a file recorded in QEMU from the synthetic source and a test tone, then decoded on a Linux host with a tool of its own (FFmpeg there is a checker, not part of MIND Core). The check reads the time order, the frame count, the size, the colour and the drift between sound and picture.
4. **H.264, H.265, AAC and MP4:** what each would take, its licence and patent position, and whether a hardware block (the A733's video engine) is DRV's to bring up first. Nothing is started before that is written down.

## Acceptance criteria

- The table in `docs/api` (or the recorder's guide from [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md)), each line labelled present, gap with an owner, or out of scope.
- The first path recorded in QEMU and checked on a Linux host as above, the numbers in this issue, labelled as QEMU's.
- Requests to DRV (hardware codecs) and STO (the durable target) where the table names them.

## Progress

**2026-12-16, step 2, the container.** `libmind/src/avi.rs` writes a 16-bit PCM stream beside the Motion JPEG frames and reads a cut file again:

- `avi::Sound { rate, channels }` and `Index::with_sound`: a second `strl` list (`auds`, PCMWAVEFORMAT), the header 324 bytes in place of 224. `Index::add_sound` writes a `01wb` chunk as `add` writes a `00dc` one; `idx1` lists both in the file's order. A file without sound is byte for byte what it was, so `record` and `camera` are unchanged.
- `avi::shape` reads this writer's header back (the frames' size and rate, the sound stream); `avi::scan` rebuilds the index of a file cut before its index and final header were written: every whole chunk from the first, up to one cut short, zeros or anything else.
- Host tests in `tests/jpeg_host.rs`: the header's fields with sound, the index's order, and a cut at every byte of a file with and without sound, rebuilt to the chunks that were whole (6 of 6 pass, this session's container). Nothing has run on a machine: no program records sound or repairs a file yet.

Still to do in step 2: a recording with sound from the microphone in `camera`, a frame's and a sound block's time on one clock, segments with a list for seeking and export, and the repair run by a program.

## Related

- [205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md) and [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md).
- [267](267-camera-and-gallery.md): the camera and gallery, which share the formats.
- [268](268-an-audio-player.md) and [269](269-a-voice-recorder.md): the sound formats.
