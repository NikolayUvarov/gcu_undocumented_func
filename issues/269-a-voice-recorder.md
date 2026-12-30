# 269 — A voice recorder: recordings made, kept, listened to and managed

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — in QEMU; real microphones as [551](551-sound-on-pcs.md) (`DRV`) brings them; compressed recordings after [268](268-an-audio-player.md)'s FLAC and Opus decoders, whose encoders are written with them · **Roadmap:** track G (user services: audio) · **Constitution:** MC-3.1, MC-4.1, MC-5.1, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-12-13, at the maintainer's request: a voice recorder.

## Problem

`listen` (`docs/voice/README.md`, 551-APP-0161) records from the microphone, for any time or until a key, shows the level and plays the recording back. But it is a test of the microphone, not a recorder:
- what it records is kept only in memory, at most 10 minutes, for its one playback, and then lost;
- it writes no file, keeps no list of recordings and cannot pause and go on.

The microphone has one capture owner at a time in `audio_gw` (`audio.wit` 1.1), so `listen`, `hear` and `voice` never mix streams. A recorder is one more such owner.

## Plan

**One program, `rec`.**
- **How it runs:**
  - `rec` in the console;
  - a `wm` window;
  - started from `wm`'s menu.
- **What it gets:**
  - `audio_gw`'s capture through the shell, as `listen` does;
  - write access only to its own `data/recordings/` (MC-3.1).
- **While it records:**
  - a mark is on the screen, as the camera's is (a request to `KRN` for the compositor, numbered in its turn);
  - the gateway logs who records.

**Recording:**
- **Controls:** start, pause, go on and stop by keys and clicks, a level meter and the time.
- **Splitting:** a recording longer than an hour is split into files of an hour.
- **Writing:** a recording is written to its file as it is made, in pieces of a second, so a power cut loses at most the last second. The file's header is completed at the stop, and repaired at the next start when a stop never came.

**Files:**
- **Format:** WAV first, 16-bit at 48 kHz, mono or stereo as the microphone gives. Then FLAC (lossless) and Opus (speech at about 24 kbit/s, an hour in about 11 MB), chosen in the settings, once 268's decoders are there and their encoders are written beside them.
- **Names:** by date and time (`2026-12-13_1423_07.wav`).
- **Marks:** pressed during the recording (M), kept with the recording in a sidecar (`.json`) until the store's assertions (track B) hold them.

**The list of recordings:**
- newest first, with their lengths;
- play (through 268's player once it is there, through `audio_gw` before that), with seeking and a speed of 0.5 to 2 times that keeps the pitch;
- rename, delete to a trash kept 30 days, and copy to another disk;
- jump to a mark.

The list is a view over the recordings as objects, not a directory tree of its own (MC-4.1).

**Later, each its own task when wanted:**
- recording started by voice, or kept running with the screen locked;
- a transcript of a recording by dictation ([250](250-voice-dictation.md)), Russian and English, kept beside it;
- noise reduction.

**Budgets:**
- **Disk:** the recorder's disk use is its own quota (MC-5.1); the time left is shown, and a full disk stops the recording cleanly with the file kept.
- **The microphone's overruns** are counted and shown with the recording, never hidden.

## Acceptance criteria

- **Host tests:**
  - the WAV writer and its repair after a cut at every second;
  - the split at an hour;
  - the marks;
  - the time-stretch's pitch kept, within a stated tolerance.
- **A QEMU suite `rec`:**
  - QEMU's microphone (silent there) recorded for 30 s with a pause, the file's format and length checked;
  - a WAV of known speech standing in for the microphone (a test source in the program, as `listen --wav` has, since QEMU's audio input cannot be fed from a file), the file's content checked against the source;
  - a recording cut by killing the program, then repaired at the next start;
  - deleted and restored from the trash.
- **On a real machine** (MC-12.1), as 551 brings its microphone: a 10-minute recording on the MacBook Pro or with the Ryzen's USB speakerphone, its overruns counted.
- **Docs:** a section in `docs/tools/README.md` and `README_RU.md`, and in `docs/voice/README.md` beside `listen`.

## Progress

- **[269-APP-0270](../issues-done/269-APP-0270-rec-records-the-microphone-into-files.done)** (2026-12-24): the program `rec`. It records, pauses, marks and stops; the files, their split and their completion after a cut; the host tests and `rec_check` in the `audio` suite.
- **[269-APP-0271](../issues-done/269-APP-0271-rec-plays-renames-and-keeps-its-recordings.done)** (2026-12-24): the list in `rec`. It plays a recording from any place or mark at 0.5 to 2 times the speed with the pitch kept, renames it with its marks, and keeps the deleted ones for 30 days; `rec_list_check` in the `audio` suite. Copying to another disk stays with `fm`, since `rec` reaches only its own directory.
  - The suites run on 0270 and 0271 together (2026-12-24, x86-64 in QEMU under TCG): `audio` and `shell` passed. `tablet` failed: its check pressed a fixed row of `wm`'s menu for `play`, and `rec` had moved it down by one. `wm` was not reached. 0272 mends the check and runs both again.
- **[269-APP-0272](../issues-done/269-APP-0272-rec-records-in-flac.done)** (2026-12-24): a FLAC encoder, `mind::flacenc`, and `rec`'s recordings in FLAC when the user chooses it; `rec_flac_check` in the `audio` suite.
  - The suites `tablet`, `wm` and `audio` run on it (a1e4ffaaa, 2026-12-24, x86-64 in QEMU under TCG, 4 CPUs): all three passed.
- **[269-APP-0273](../issues-done/269-APP-0273-rec-records-speech-in-opus.done)** (2026-12-24): an encoder of speech in Opus, `mind::opus::enc`, and `rec`'s recordings in Ogg Opus at about 23 kbit/s; `rec_opus_check` in the `audio` suite.
  - The suites `audio`, `tablet` and `wm` passed on it (QEMU x86-64, TCG, 4 CPUs, a full image of fa7811560, 2026-12-24). The first run stopped at `rec_check`, which still expected the help and usage texts from before Opus; the check was brought up to date.
- **The criteria met in QEMU and on the host:** all of them but one. The QEMU checks are in the `audio` suite (`rec_check`, `rec_list_check`, `rec_flac_check`, `rec_opus_check`), not in one of their own.
- **Left of this task:** a 10-minute recording on a real machine, its overruns counted.
- **Waits on others:** who may have the microphone and the mark while it is open ([205-KRN-0429](205-KRN-0429-the-microphone-lent-like-the-camera-and-its-mark.md)); a real microphone ([551](551-sound-on-pcs.md)).

## Related

[551](551-sound-on-pcs.md) and [551-APP-0161](551-APP-0161-listen-for-any-time-until-a-key-and-live.md) (`listen`), [268](268-an-audio-player.md) (the player, FLAC and Opus), [250](250-voice-dictation.md) (dictation), `docs/voice/README.md`.
