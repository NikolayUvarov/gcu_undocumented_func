# 268-APP-0388 — The sound goes on while `play` reads a cover longer than its file plays

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress · **Blocked by:** — · **Roadmap:** G / [268](268-an-audio-player.md) · **Constitution:** MC-12.1

## Problem

`KRN`, 2026-12-31: `play covers` on PCU (4 CPUs, QEMU under TCG, x86-64) read the PNG cover of 1500 by 1500 dots in 1480 to 1497 ms and had one underrun in the second of sound that played meanwhile, twice, on fdba2b5afe. On x32 the same tree took 328 ms and had none. "x86: services, storage, audio" is kept off PCU in the gate for it.

While a cover is decoded, the queue was filled from the file whose sound was being made, and its end was left to the main loop. The file of the check plays for a second. A cover read for a second and a half outlasts it, and the file after it was not joined until the cover was done. The calls themselves came often enough: one for each 65 536 dots, about 42 ms there, beside a queue of 400 ms.

Of an interlaced PNG or GIF ([000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done)) all passes are read before the first row is given, and no call came until then.

## Plan

- One function makes the sound step by step, joining and reading the next file too; the main loop and the reading of a cover both call it.
- `mind::png` and `mind::gif` tell how much of an interlaced picture was read, before its rows come.

## Acceptance criteria

- [x] A host test counts the calls for plain and interlaced PNG and GIF pictures.
- [ ] `play_check` passes on PCU, where it failed.

## Related

- [268-APP-0264](../issues-done/268-APP-0264-the-cover-on-plays-screen.done), the cover on `play`'s screen.
- [268-APP-0261](../issues-done/268-APP-0261-play-without-gaps.done), one file after another without a gap.
