# 13 — Checking a recording's sound and pictures in QEMU: a test tone through ALSA, and the host's FFmpeg as the checker

**Revision:** 2026-12-17 (section 2a added, section 2's pace corrected), branch `claude/wizardly-franklin-kec1a9`. **Track:** `APP`. **Why:** task 205-APP-0196 checks `camera`'s recordings in QEMU, away from any board. Its first checks recorded QEMU's silence, which shows the timing and the container but not what was heard. This file records what was learned on the way to a test tone, and what the host's FFmpeg reads of `camera`'s files.

**Configuration** (this track's cloud container, 4 CPUs, no KVM):
- **QEMU:** 8.2.2 (Ubuntu package `qemu-system-x86` 1:8.2.2+ds-0ubuntu1.20), x86-64 under TCG, with `-device intel-hda -device hda-duplex`.
- **ALSA:** `libasound2t64` 1.2.11-1ubuntu0.3, used by QEMU's module `audio-alsa.so`.
- **FFmpeg:** 6.1.1-3ubuntu5, as a checker on the host only. It is not part of MIND Core and nothing in an image uses it.

## 1. QEMU's audio back ends here

- **What exists.** `qemu-system-x86_64 -audiodev help` lists `none`, `alsa`, `oss` and `wav`. Other packages of QEMU may list others; the suite asks the same question before it relies on `alsa`.
- **`none` gives silence.** With `-audiodev none`, the HD Audio microphone that the audio gateway (`audio_gw`) captures gives zeros at its rate. In the `cameras` suite (205-APP-0196, 2026-12-16), `camera -c 0 -r 10 -t 3 -a` wrote 144 000 samples at 48 kHz, all silence. The gateway reported 7 overflows, 1401.6 ms lost: TCG's slow encoder kept `camera` from reading the gateway's capture of about 340 ms in time. Silence can check the timing and the file, but not the samples' order, their channels or their rate.

## 2. ALSA's `file` plugin as a microphone

**The method.** A configuration of ALSA's own, named by `ALSA_CONFIG_PATH`, defines a capture device whose samples come from a raw file, and QEMU's `alsa` back end opens it:

```
pcm.tone { type file slave.pcm { type null } file "<file kept>" infile "<raw file>" format "raw" }
pcm.quiet { type null }
```

The plugin also writes what it gave to `file`: after ten reads of 96 frames by the probe below, that file held 3840 bytes (2026-12-17). The suite keeps it, to measure how fast QEMU read the device (section 2a); it was `/dev/null` before.

QEMU is started with `-audiodev alsa,id=snd0,in.dev=tone,out.dev=quiet,in.frequency=48000,in.channels=2,in.format=s16,in.try-poll=off,out.try-poll=off`. The raw file holds 16-bit little-endian stereo at 48 kHz: 500 Hz on the left and 1000 Hz on the right, so a whole cycle of both is 96 frames, repeated for 60 s.

**Verified** with a probe through `ctypes` (the one `tests/qemu_smoke.py`'s `TONE_PROBE` runs), 2026-12-16:
- `snd_pcm_open("tone", capture)` and `snd_pcm_set_params(S16_LE, interleaved, 2 channels, 48000)` both returned 0.
- **The file's samples, in order.** `snd_pcm_readi` of 4800 frames returned 4800 frames, byte for byte the file's first 19 200 bytes. A second read returned the next 4800.
- **Not paced.** The read took under 0.1 ms: the device gives the file as fast as it is asked. QEMU does not pace it to the guest's need, as this note said before 2026-12-17: its HD Audio codec runs such a microphone up to 1.4 times as fast as real time (section 2a).
- **Past the file's end: zeros.** With a file of 1000 frames, a read of 1500 returned 1500 frames, the last 500 of them zeros. The suite's file is therefore far longer than the capture it needs: the gateway runs HD Audio's capture only while a program records (`audio_gw/src/hda.rs`, `record_start` and `record_stop`), which the suite's steps add up to about 15 s (an estimate, not measured).

**The tone as the guest hears it** through QEMU's HD Audio, the `cameras` suite at b6fca1e5c (2026-12-16, this container):
- `camera -c 0 -r 10 -t 3 -a` wrote 144 000 samples. FFmpeg measured 499.3 Hz on the left and 999.7 Hz on the right over the 1.50 s heard. The rest, 1495.9 ms, was silence: the audio gateway reported 5 overflows, 2609.5 ms lost under TCG's slow encoder, and `camera` puts silence in their place.
- A recording killed and repaired: 500.0 Hz and 1000.0 Hz over 1.31 s.
- Three 1 s segments: the tone heard for 1.69 s in all.
- **The tone never pauses, and that showed a bug.** With it, a recording killed after 4 s held 1 frame and 2.6 s of sound. `camera` read the gateway until a read came back empty, and under TCG every read found a few new samples, so the frames waited. Silence from `-audiodev none` had not shown this. `camera` now stops at a read short of its buffer (205-APP-0196).

## 2a. The tone's pace: QEMU's codec hurries a back end that always has more

**Found** (205-APP-0196, 2026-12-17): KRN's gate on x32 returned `camera_sound_check` with a drift of +1163.0 ms, over its bound of 500 ms, and 0 overflows. In this container, with two busy loops beside QEMU, it was +1149.8 ms. The sound's clock ran ahead of the monotonic clock: 3 s of samples came in about 1.85 s.

**Ruled out first, a negative result.** The guess was that a loaded machine answered `record_start` late while the device already recorded, so that `camera`'s start was late. `camera` was made to take its start from its first read of all the gateway held, within the call that started the capture. The drift stayed at +1149.8 ms, so that change was taken out.

**The cause, from QEMU's source** (tag v8.2.2 on github.com/qemu/qemu, read 2026-12-17; `hw/audio/hda-codec.c`, GPL-2.0 or GPL-3.0, SHA-256 `4ed3f521130aab77cf329bb4d8de94c6870a8054bd9ea66f7e1a12fe73f31159`; `audio/audio.c`, GPL-2.0-or-later as QEMU's, SHA-256 `b77b325c191410b46d53ff6e8820911bdd0fe292e539cf205366805a8de7da03`). Facts only:
- `hda-duplex` has `use-timer`, on by default (`-device hda-duplex,help` on this host's 8.2.2 says `default: true`).
- With it, the codec's capture stream hands the guest's DMA what its own timer says is due: the stream's bytes a second times the virtual clock's time since a start it keeps, checked every 1 ms. The bytes come from a buffer of 8192 bytes, which it fills from the back end.
- Each time the back end gives it samples, it moves that start. With its buffer more than half full by over a quarter of it (2048 bytes), it moves it 4 ms earlier; by over an eighth, 1 ms earlier; less than half full by over an eighth, 1 ms later. So it moves its own clock towards the back end's, as if the back end were a sound card with a clock of its own.
- The audio core gives the back end's samples on its timer, every 10 ms unless `timer-period` says otherwise (`audio.c` sets 10000 µs).
- ALSA's `file` plugin over a `null` device has as many samples as are asked, at once (section 2). The codec's buffer is then full each time, so its start moves 4 ms each 10 ms: **an inference, not measured as such:** up to 1.4 times real time.

**Measured** (this container, the `cameras` suite with two busy loops on the host's 4 CPUs, 2026-12-17). The host polled the size of the plugin's `file` every 10 ms while `camera -c 0 -r 10 -t 3 -a` ran:
- QEMU read the tone at 1.437 of real time on the host's monotonic clock, between the file's first and last growth.
- `camera` said a drift of +1179.5 ms over 3044.4 ms of the guest's monotonic clock: 1.387 of it. Why QEMU's pace came out above 1.4 is not explained here.
- A recording killed after 4 s held 3.7 s of frames and 5.5 s of sound.

**Not seen before, a guess why:** the runs of 2026-12-16 with the tone lost samples in 5 overflows of the gateway, and their drift was not recorded. `camera` now reads the gateway three times a frame and lost none here, so the device's pace shows whole.

**What the suite does with it.** `device_pace` in `tests/qemu_smoke.py` measures that pace, and `camera_sound_check` asks that the drift be `(pace - 1) × the time camera measured it over`, within the same 500 ms: here 1330.4 ms was expected and 1179.5 ms said. With `-audiodev none` the pace is taken as 1: the run of 2026-12-16 with silence said a drift of -0.5 ms. `camera`'s summary says that time (`DRIFT … MS OVER … MS`) for this. The microphone itself was not made real-time: ALSA offers no timed device without a sound card or a server here, and a shorter buffer only makes it slow when QEMU's timer is late.

**An overflow takes that drift away** (KRN's five runs of 2026-12-24 and two of ours, after which the check knows it). The gateway says that it dropped sound, not how much. `camera` works that out by the clock: what is missing for the time gone, put back as silence. A fast device is ahead of the clock, so a part of what was dropped, or all of it, is made up by what it was ahead. The sound is on the clock again and drifts anew from there.
- **KRN's container,** 6 to 10 overflows in 3.5 to 4.3 s: the device at 1.424 to 1.431 of real time, 1502 to 1838 ms of drift expected of that pace, 1.5 to 67.1 ms said.
- **This container,** the `cameras` suite with nothing beside it: 3 overflows, 0.0 ms missing by the clock, +1022.6 ms over 3073.3 ms at 1.437; and in the segments' recording 4 overflows and +503.2 ms over 3059.4 ms.
- **So with an overflow** the drift said lies anywhere from none to all of what the pace gives, and "nothing lost" may stand beside one. The suite asks for that range, the same 500 ms on both sides of it; without an overflow it asks for the whole as before.
- **What this means for a recording:** its sound keeps the time of its pictures after an overflow, and the length of the silence is what the clock lacked, not what the device dropped.

These are QEMU's figures under TCG, not a board's (MC-12.1). A sound card's clock is its own, and `camera` measures it the same way.

**Not verified:** **guess:** QEMU's ALSA back end polls the device's descriptors by default, and a `null` device's descriptor is believed always ready, which would keep QEMU's loop busy. The suite turns polling off for that reason. This was not observed either way.

**Where it cannot run.** Where QEMU lists no `alsa`, or the probe does not return the file's first cycle, the suite uses `none` and says that the microphone gives silence.

## 3. What the host can check of the tone

`tests/qemu_smoke.py`'s `tone_heard` reads 16-bit stereo:
- **Silence.** Runs of 8 or more frames that are zero in both channels. The tone itself is zero in both only at every 48th frame, one frame at a time.
- **Frequency.** Each channel's frequency comes from its sign changes between frames that are both heard.

On a synthetic recording (3 s of the tone at 0.3 of its level, 300 ms of silence in the middle, the phase moved by 37 frames after it):
- it measured 499.8 Hz and 999.8 Hz;
- it found exactly 14 400 silent frames;
- with the channels swapped, it read 999.8 Hz on the left;
- with the data labelled 44.1 kHz, it read 459.2 Hz and 918.6 Hz.

So a swapped channel order or a wrong rate in the file's header moves the measured frequencies far outside the suite's 3 %.

## 4. What FFmpeg reads of `camera`'s files

On 2026-12-16 `ffprobe` and `ffmpeg` 6.1.1 read the AVI files `camera -a` wrote in QEMU (205-APP-0196):
- **The streams.** Motion JPEG frames, 320 × 240 at 10/1, and the sound as `pcm_s16le`, 48 000 Hz, 2 channels.
- **The sound's length.** Decoded to raw, the sound is exactly as long as the frames: 3 s, 576 000 bytes.
- **A repaired file.** A file cut by a kill and repaired by `camera -f` read as its 21 frames and 157 946 samples.
- **Empty chunks.** `camera` writes an empty `00dc` chunk for a frame it repeats, and `ffprobe` counted those among `nb_frames`: 30 frames with 5 pictures.

These are QEMU's results in one container, not a board's (MC-12.1). They show that another decoder reads the files as written. They prove nothing about other players (MC-12.2).
