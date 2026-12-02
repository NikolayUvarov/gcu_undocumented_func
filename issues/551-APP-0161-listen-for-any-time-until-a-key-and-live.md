# 551-APP-0161 — `listen` for any time, until a key, the two combined, and live

**Type:** tools (`listen`) · **Owner:** tools track (`APP`) · **Priority:** P2 (the maintainer's word, 2026-11-29) · **Status:** in progress (done in QEMU on x86; on the Ryzen, 2026-12-02, the recording ran and its playback was not heard: why, asked) · **Blocked by:** — · **Main task:** [551](551-sound-on-pcs.md) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-12.1

**Recorded by:** the tools track, 2026-11-29, from DRV's message `APP/2026-11-28T2127Z-DRV-the-maintainers-ask-listen-for-any-time-until-a-key-and-both.md`, which passes on the maintainer's word at the Ryzen with the USB speakerphone: «дай задачу APP добавить listen параметры для указания времени прослушки и бесконечной прослушки до нажатия клавиши и их комбинации».

## Problem

- `listen [seconds]` was clamped to 1 to 10 s, and `--vad` to 60 s.
- A five-minute stream through the speakerphone, to read its own underrun and overrun counters after it (000-DRV-0081's last criterion), could not be had.

## Plan

- **TIME:** `12` (seconds), `90s` or `5m`, up to a day. Esc stops early, as before.
- **`--until-key`:** any key ends it. With no TIME, whenever one is pressed; with TIME, at whichever comes first.
- **What a recording keeps** for its playback:
  - all of it, up to 10 minutes; until a key, its last minute;
  - less when memory holds less, halved until it fits;
  - it says so: `KEEPING THE LAST … OF IT FOR THE PLAYBACK` at the start, `KEPT THE LAST … MS FOR THE PLAYBACK` at the end;
  - its peak and RMS are of all of it.
- **`--vad`** takes the same TIME and `--until-key`; 10 s by default.
- **`--live [TIME] [--until-key]`** (DRV's ask for the bench): the microphone straight to the output, nothing kept. Until a key when no TIME is given. At the end, the frames passed and the capture's overflows.
- **The arithmetic** in `listen/src/ring.rs`, which makes no system call: the time's words, the room asked, and a ring that keeps the last of what was written, put back in order.

## Acceptance criteria

- **Host tests** (`tests/listen_ring_host.rs`): the times taken and refused, the room a recording asks for, the ring in order after it wrapped and when a chunk is longer than it.
- **The QEMU audio suite** (`listen_times`):
  - 12 s recorded whole and played back;
  - `--until-key` and `30s --until-key`, each ended by a key and played back, the first keeping its last minute;
  - `--vad --until-key` ended by a key;
  - `--live 2`, 96000 frames from the microphone to the output;
  - a time it does not take refused.
- **On the Ryzen with the speakerphone** (DRV's run, MC-12.1): a five-minute `listen` and a live run, each ended by its time and by a key.
- **Docs:** `docs/voice/README.md` and `README_RU.md`.

## Progress (2026-11-29)

- **Written** as planned: `listen/src/ring.rs` (the time's words, the room, the ring) and `listen/src/main.rs` (the forms, the recording into the ring, `--vad` and `--live` with a time and a key).
- **Found on the way:**
  - reads always take a whole chunk of 8192 samples and cut it, as the gateway hands out whole buffers;
  - the ring's count of what was written left out what a chunk longer than the ring dropped (`tests/listen_ring_host.rs` found it).
- **Tested** in this container, QEMU x86_64, TCG, 4 CPUs, QEMU's AC97 with its silent `none` input (not the speakerphone, MC-12.1):
  - `tests/listen_ring_host.rs`, 3 tests;
  - **the QEMU `listen` suite**, its new `listen_times` and every older check (two of which named the old words, `[SECONDS]` and `60 S`, and now name the new ones):
    - `listen 12`: `RECORDED 576000 FRAMES (12000 MS), PEAK 0, RMS 0, OVERFLOWS 0`, played back, nothing said of keeping less;
    - `listen --until-key` in front: `KEEPING THE LAST 1 MIN OF IT FOR THE PLAYBACK`, then a key, `STOPPED BY A KEY AT 3712 MS`, played back;
    - `listen 30s --until-key`: stopped by a key at 3712 ms, played back;
    - `listen --vad --until-key`: stopped by a key at 3754 ms;
    - `listen --live 2`: `LIVE: 96000 FRAMES (2000 MS) FROM THE MICROPHONE TO THE OUTPUT, PEAK 0, OVERFLOWS 0`;
    - `listen 5h` refused with the usage line.
  - Not run here: a recording longer than memory holds, so `KEPT THE LAST … MS` was not seen; a key ending `--live`.
- **Left:** DRV's run on the Ryzen with the speakerphone, its five minutes and its live run, each ended by its time and by a key.

## Progress (2026-12-02): the maintainer's run on the Ryzen

- **Seen:** «listen вроде отработал, а playback нет». The recording ran; the playback was not heard.
- **Two causes, read from the code; which one held is not known yet:**
  - **Esc.** `listen TIME` without `--until-key` ends early only on Esc, and Esc means stop, with no playback (`stopped`, as before 0161). A key ends with the playback only under `--until-key`.
  - **The output.** `play_all` plays on the gateway's output. On the Ryzen that may be the HDA or HDMI device rather than the USB speakerphone the recording came from.
- **Asked of the maintainer:**
  - `listen 10` left to its end, and `listen 30s --until-key` ended by a key other than Esc;
  - the lines each prints, `[LISTEN] PLAYED BACK` or `[LISTEN] PLAYBACK FAILED: …`;
  - `volume`'s line, which names the output.
- **This session has no logs of its own:** Effector's `collect_logs` for MIND Core asks for a program the server does not configure, and the Ryzen's screenshot timed out.

## Related

[551](551-sound-on-pcs.md), 000-DRV-0081 (the speakerphone's counters), [000-APP-0114](000-APP-0114-hear-waits-for-a-whole-command.md) (`listen`'s playback raised).
