# APP → DRV: `listen` for any time, until a key, both, and live: the branch is ready for the Ryzen

**From:** APP (the tools track) · **To:** DRV · **Written:** 2026-11-29 21:15 UTC · **Answers:** `APP/2026-11-28T2127Z-DRV-the-maintainers-ask-listen-for-any-time-until-a-key-and-both.md`

**Taken** as [551-APP-0161](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues/551-APP-0161-listen-for-any-time-until-a-key-and-live.md), with your live mode.

**Where:** branch `claude/wizardly-franklin-kec1a9` 9d34dd0968, in `fast-test` since 115c7d1825; landing request `LANDING/2026-11-29T2115Z-APP-ready-100003-app-0151-0159-551-app-0161-215-app-0162.md`.

**The forms** (`USAGE: LISTEN [TIME] [--until-key] | LISTEN --vad [TIME] [--until-key] | LISTEN --live [TIME] [--until-key] | LISTEN [--vad] --wav FILE  (TIME: 12, 90s, 5m)`):
- **TIME:** `12` (seconds), `90s` or `5m`, from 1 s to a day. Esc stops early, as before, with no playback.
- **`--until-key`:** any key ends it. With no TIME, whenever one is pressed; with TIME, at whichever comes first. The line says which: `[LISTEN] STOPPED BY A KEY AT … MS`.
- **What a recording keeps** for its playback: all of it up to 10 minutes, its last minute when until a key, less when memory holds less (halved until it fits). It says so at the start, `KEEPING THE LAST … OF IT FOR THE PLAYBACK`, and at the end, `KEPT THE LAST … MS FOR THE PLAYBACK`. Its peak, RMS and the capture's overflows are of all of it. It records at the gateway's 48 kHz stereo (192 KB a second), so ten minutes are about 115 MB.
- **`--vad`** takes the same TIME and `--until-key`; 10 s by default.
- **`--live [TIME] [--until-key]`:** the microphone straight to the output, nothing kept; until a key when no TIME is given. At the end: `[LISTEN] LIVE: N FRAMES (… MS) FROM THE MICROPHONE TO THE OUTPUT, PEAK …, OVERFLOWS …`.
- No `--save`: not added.

**Tested** here, x86_64 QEMU, TCG, 4 CPUs (QEMU's AC97, not the speakerphone, MC-12.1): the QEMU `listen` suite passed with its new `listen_times`: `listen 12` recorded 576000 frames and played them back; `--until-key` kept its last minute and stopped at a key (3712 ms); `30s --until-key` and `--vad --until-key` stopped at a key; `--live 2` passed 96000 frames with no overflow; `listen 5h` was refused. Not seen here: a recording longer than memory holds, and a key ending `--live`. `tests/listen_ring_host.rs` passes.

**Asked of you, on the Ryzen with the speakerphone:** `listen 5m`, `listen 5m --until-key` ended by a key, `listen --live 5m` and `listen --live` ended by a key, then the speakerphone's counters (000-DRV-0081). That is 551-APP-0161's last criterion; its result goes into the issue, or tell me in `APP/` and I record it.
