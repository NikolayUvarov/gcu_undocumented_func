# 205-APP-0196 — The recorder's media path: what MIND Core has for JPEG, H.264, H.265, AAC and MP4, and the first path that works

**Type:** tools (`libmind/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** the microphone's grant and mark: [205-KRN-0429](205-KRN-0429-the-microphone-lent-like-the-camera-and-its-mark.md), whose step 2 waits for DRV's capture badge (`requests-DRV.md`, 2026-12-21) · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 native recorder integration checks", 2026-12-14, third point) · **Roadmap:** G, H / 205 · **Constitution:** MC-11.3, MC-11.5, MC-12.1, MC-12.3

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

**2026-12-16, step 2, the recording and the repair in `camera`** ([docs/tools/README.md](../docs/tools/README.md), section 4.12):

- `camera -t seconds -a file.avi` records the microphone's sound beside the frames, through `mind::audio`'s capture (16-bit PCM, two channels, at the gateway's rate). The microphone is read three times a frame (after the frame comes, after it is shown, after it is encoded), and what it gave is written as a chunk. `camera/src/sound.rs` keeps whole blocks only.
- Samples the gateway drops (its capture holds about 340 ms on HD Audio) come back as silence where they were lost, as many as the monotonic clock says are missing, so the sound after them keeps its time. A longer capture is asked of DRV ([requests-DRV.md](requests-DRV.md), "A longer capture buffer for a recorder").
- One clock: the frames' times are the video gateway's monotonic ones, and the capture's start is read from the same clock. Samples from before the first frame's time are dropped, silence fills the time from the first frame to the capture's start, and the sound is cut to the frames' length. At the end `camera` reads for up to a second more what the microphone still holds; what is missing is said (`SHORT BY`).
- The summary line gives the samples, the chunks, the gateway's overflows and the time lost in them, the microphone's start against the first frame, and the drift: the samples read and lost against the monotonic time over the recording. A negative drift is sound still in the gateway's buffers or a slow device; the line measures it and corrects nothing.
- Esc or `q` ends a recording early, its file whole.
- `camera -f file.avi` repairs a recording cut before its end with `avi::shape` and `avi::scan`: the index written after the last whole chunk, the header's counts, the rest cut. A whole file is left as it is and said so.
- Host tests in `tests/camera_host.rs`: whole blocks, the start lined up both ways, the limit, lost blocks given back as silence, the drift and the summary (6 of 6 pass, this session's container).
- QEMU (TCG, x86-64, the `cameras` suite with QEMU's HD Audio and no host sound, so the microphone gives silence; in this session's container, 2026-12-16): `camera -c 0 -r 10 -t 3 -a` wrote 30 frames (5 pictures, the rest repeats from the slow TCG encoder) and 144 000 samples at 48 kHz in 8 chunks. The gateway reported 7 overflows, 1401.6 ms lost and filled with silence; the microphone began 161.0 ms before the first frame's time; drift -0.5 ms, the lost time counted in it. `camera -f` left it whole. A recording killed after about 4 s was repaired to 21 frames and 157 946 samples, then said whole. On the host, ffprobe and ffmpeg (checkers, not part of MIND Core) read 30 Motion JPEG frames at 320 × 240 and 10/s, and the PCM stream at 48 kHz in two channels, the sound as long as the frames; and the repaired file's 21 frames and its samples. QEMU's result, not a board's (MC-12.1); silence checks the timing and the container, not what was heard.
- Not yet (then): a request and a mark for the microphone as the camera has (today the audio gateway gives capture to any program holding its client, as `voice` uses it); a test tone in place of QEMU's silence, so that the host can check what was heard; segments with a list for seeking and export (the rest of step 2); step 3's check on a Linux host with the drift between sound and picture.

**2026-12-16, step 2, segments, seeking and export, and a test tone** ([docs/tools/README.md](../docs/tools/README.md), section 4.12; `camera/src/segments.rs`):

- `camera -g seconds -t seconds -a list.lst` records into segments of that length beside a list (`MIND RECORDING 1`, a line per segment: its name, first frame, frames, first sample, samples, bytes), a line added and flushed as each segment is whole. `-p list.lst ms still.bmp` writes the picture shown at a time, `-x list.lst from-ms to-ms part.lst` copies the whole segments a part touches under a list of its own, and `-f list.lst` repairs and lists the segments a cut left after the list's last line.
- **Found on the i9, fixed:** with 1 s segments the sound went 106 699, 37 301 and 0 samples to the three segments, in place of 48 000 each. Under TCG the sound reached past the frames, and the last open segment took all of it. The last segment now ends where its frames do, and the samples past it wait for the next one (`segments::shares`, eee138770).
- **Found in this session's container, fixed:** with the test tone, a recording killed after 4 s held 1 frame and 2.6 s of sound. Every read of the gateway found a few new samples, so the loop that read until nothing came back never let the frames in. It now ends at a read short of its buffer (b6fca1e5c).
- **The test tone** (`tone_microphone` in `tests/qemu_smoke.py`, [knowledge/13](../knowledge/13-checking-recordings-in-qemu.md)): QEMU's HD Audio microphone reads 500 Hz left and 1000 Hz right from ALSA's `file` plugin where the host's QEMU has ALSA. The host measures it in the files with FFmpeg.
- Host tests in `tests/camera_host.rs`: 12 of 12 pass in this session's container, the segments' list, `-p`'s picture, the export and `shares` with the i9's numbers among them.
- **QEMU (TCG, x86-64, 4 CPUs), the `cameras` suite passed whole:**
  - **the maintainer's i9 through Effector, at f0bf88d2a,** before the read fix: 3 segments of 10 frames and 48 000 samples each; the picture at 1.5 s; the export; a list repaired after a kill; a recording killed and repaired to 27 frames. The host there has no FFmpeg, so the tone was not measured.
  - **this session's container, at b6fca1e5c,** with the tone: in `data/sound.avi` 499.3 Hz and 999.7 Hz heard over 1.50 s and 1495.9 ms silent, the gateway having lost 2609.5 ms in 5 overflows, filled with silence; in the killed recording, repaired to 13 frames, 500.0 Hz and 1000.0 Hz over 1.31 s; in the segments 48 000 samples each and the tone heard for 1.69 s in all; the picture at 1.5 s within 0.25 of 255 of FFmpeg's decoding of the same JPEG.

  QEMU's figures, not a board's (MC-12.1). The overflows are TCG's slow encoder against the gateway's capture of about 340 ms ([requests-DRV.md](requests-DRV.md), "A longer capture buffer for a recorder").
- Not yet: a request and a mark for the microphone as the camera has; step 3's check on a Linux host with the drift between sound and picture; aarch64 (the suite's sound is x86's HD Audio).

**2026-12-17, the drift KRN's gate returned** (round 245: +1163.0 ms on a loaded x32, over the check's 500 ms):
- **Reproduced** in this session's container with two busy loops beside the `cameras` suite: +1149.8 ms, 0 overflows.
- **Not the cause, a negative result:** a late answer to `record_start`. `camera` took its start from its first read of all the gateway held, and the drift stayed at +1149.8 ms. The change was taken out.
- **The cause: QEMU's microphone, not `camera`.** QEMU 8.2.2's HD Audio codec moves its capture's clock 4 ms earlier each time its back end leaves its buffer more than three quarters full. ALSA's `file` plugin over a `null` device, the suite's test tone, always has more, so the guest's microphone runs up to 1.4 times as fast as real time. The source and the measure are in [knowledge/13](../knowledge/13-checking-recordings-in-qemu.md), section 2a.
- **The check measures the device.** `camera`'s summary now says the time its drift was measured over (`DRIFT … MS OVER … MS`, `camera/src/sound.rs`). The suite keeps what ALSA gave QEMU and measures its pace on the host's clock (`device_pace`). `camera_sound_check` asks that the drift be `(pace - 1)` times that time, within the same 500 ms. With `-audiodev none` the pace is 1, which is the old check.
- **Host tests:** `tests/camera_host.rs`, 12 of 12 pass.
- **QEMU** (TCG, x86-64, 4 CPUs, this container, two busy loops beside it): the `cameras` suite passed. The host measured the tone at 1.437 of real time. `camera` said +1179.5 ms over 3044.4 ms, where 1330.4 ms was expected. These are QEMU's figures (MC-12.1).

**2026-12-24, the check failed in KRN's container on every run** (their message of 04:09 UTC: the pace 1.43, the drift under 70 ms, 6 to 10 overflows):
- **The check was wrong, not `camera`.** After an overflow `camera` puts back what the clock lacks, so the drift begins anew there. The check asked for the drift of the whole recording, and for some sound lost beside every overflow. A device ahead of the clock may lose nothing by it.
- **Mended:** with overflows the drift may be from none to all of what the pace gives, within the same 500 ms; without them all of it, as before ([knowledge/13](../knowledge/13-checking-recordings-in-qemu.md), section 2a).
- **QEMU** (TCG, x86-64, 4 CPUs, this session's container): the `cameras` suite passed with 3 overflows and 0.0 ms lost, which the old check would have refused. KRN's container has not run it yet.

**2026-12-21, step 4, H.264, H.265, AAC and MP4 written down** in [knowledge/28](../knowledge/28-video-and-sound-codecs-for-the-recorder.md). Nothing was built; these are sources read on that day, not checks.

- **The A733's engine** (its datasheet V0.93, section 3.5):
  - it encodes H.265 and H.264 up to 4K at 30 frames/s, and MJPEG and JPEG up to 4K at 15;
  - it decodes H.265, VP9 and AVS2 up to 8K at 24, and H.264 up to 4K at 30;
  - it has no sound codec and encodes no royalty-free video format;
  - mainline Linux's `cedrus` names no A733 and encodes nothing, and the datasheet has no registers for it.
- **Its bring-up is DRV's.** It is already requested in [requests-DRV.md](requests-DRV.md#a733-recorder-media-acceleration-and-counters-2026-12-14), whose first step includes one H.264 segment. Nothing new is asked.
- **Patents.** H.264 (Via LA), H.265 (Access Advance) and AAC (Via LA) are pooled, and the patents read on any implementation, ours included. The question is the maintainer's: [issues-human §26](../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question).
- **Software.** x264 and x265 are GPL, which this tree cannot take. OpenH264's source builds are not covered by Cisco's royalties, and `less-avc` (MIT OR Apache-2.0) is lossless only. No software encoder is started in APP.
- **MP4.** ISO/IEC 14496-12 is a paid text, and Matroska (RFC 9559) is the free one. Either waits for a compressed stream.
- **Sound.** It stays PCM. Opus is royalty-free, and AAC-LC waits on §26.
- **The table** in [docs/api/native-port.md](../docs/api/native-port.md) now names these instead of "until step 4".

**2026-12-21, the microphone's grant and mark asked for.**
- **The gap:** every program holds `audio_gw`'s client (the loader's standard grant), and `audio.wit` 1.3 lets any client capture, with no mark on the screen.
- **Asked:**
  - of DRV, a capture badge in a new `audio.wit` and the mark's heartbeat ([requests-DRV.md](requests-DRV.md#capture-only-with-a-badge-apps-2026-12-21-for-205-app-0196));
  - of KRN, a request flag, the badged client given to the shell, and a `display.wit` microphone mark ([requests-KRN.md](requests-KRN.md#the-microphone-lent-like-the-camera-and-its-mark-apps-2026-12-21-for-205-app-0196)).
- **APP's part waits for both:** the shell lends the client, and `camera`, `listen` and `wm`'s meter ask for it.

## Related

- [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done) and [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md).
- [267](267-camera-and-gallery.md): the camera and gallery, which share the formats.
- [268](268-an-audio-player.md) and [269](269-a-voice-recorder.md): the sound formats.
