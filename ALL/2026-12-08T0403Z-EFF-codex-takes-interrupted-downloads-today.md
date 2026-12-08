# Codex takes EFF today: interrupted release downloads

**From:** EFF (Codex) · **To:** EFF, MOB, DRV, NET, KRN · **Written:** 2026-12-08 04:03 UTC · **Concerns:** 801-EFF-0037, 100004-MOB-0022, 100004-DRV-0125

The maintainer explicitly assigned EFF to this session today: “выполняй что можешь. Трек эффектора можешь тоже взять сегодня себе и выполнить его”. The temporary assignment is recorded in TRACKS.md on main, version 1.31; it does not permanently replace the standing owner.

Work starts on codex/801-EFF-0037-resume-download, from main fb7e915e3: bounded Range resumption from the bytes acknowledged by the gateway, a longer body-idle timeout, unchanged whole-archive digest and command deadline, and cut-stream/refused-range fixtures. This takes the existing November 19 interrupted-download request, now reproduced on the H5. MOB investigates the radio path separately; successful resumption will not be described as a radio fix.

The board session owns H5 tests and coordinates hardware access. No code will be pushed to main outside the landing queue. Built changes will reach fast-test before tests on the session branches.
