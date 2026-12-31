# 268-APP-0388 — The sound goes on while `play` reads a cover longer than its file plays

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress · **Blocked by:** — · **Roadmap:** G / [268](268-an-audio-player.md) · **Constitution:** MC-12.1

## Problem

`KRN`, 2026-12-31: `play covers` on PCU (4 CPUs, QEMU under TCG, x86-64) read the PNG cover of 1500 by 1500 dots in 1480 to 1497 ms and had one underrun in the second of sound that played meanwhile, twice, on fdba2b5afe. On x32 the same tree took 328 ms and had none. "x86: services, storage, audio" is kept off PCU in the gate for it.

While a cover is decoded, the queue was filled from the file whose sound was being made, and its end was left to the main loop. The file of the check plays for a second. A cover read for a second and a half outlasts it, and the file after it was not joined until the cover was done. The calls themselves came often enough: one for each 65 536 dots, about 42 ms there, beside a queue of 400 ms.

Two more causes were found on the way, both on a busy machine and without any cover:

- **The filter** that changes a file's rate was made at the join: 67 to 202 ms on PCU, with at most 400 ms queued.
- **The disk:** the place in the list was written in one go at each change of files (361 to 1736 ms in this container beside four busy loops), and the next file was read between two writes of the sound. Read in long steps it held the sound up; read in short ones, a file of 1.4 MB was not there when the 1.5 s before it were over.

Of an interlaced PNG or GIF ([000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done)) all passes are read before the first row is given, and no call came until then.

## Plan

- One function makes the sound step by step, joining and reading the next file too; the main loop and the reading of a cover both call it.
- `mind::png` and `mind::gif` tell how much of an interlaced picture was read, before its rows come.
- The next file is read, opened and given its filter by a thread of the program, while the sound is made.
- What `play` keeps for itself is written a call at a time, while enough sound is queued.
- `play_check`'s own files follow what the emulated machine can do. Its demands stay as they were: no underrun, no silence inside a file or between two.
  - 3.5 s of the FLAC's tones come before the file of 1.4 MB. That disk gives 1.4 to 2.1 MB/s, which is about that file's own rate, and 1.5 s were not enough on a busy machine.
  - The large cover is looked at in a file of 9 s. The files go on while a cover is read, so in one of 1.5 s it was sometimes gone before the picture was taken.

## Acceptance criteria

- [x] A host test counts the calls for plain and interlaced PNG and GIF pictures.
- [x] Host tests: a filter made ahead changes no sound; what is kept is written a call at a time.
- [ ] `play_check` passes on PCU, where it failed.

## Related

- [268-APP-0264](../issues-done/268-APP-0264-the-cover-on-plays-screen.done), the cover on `play`'s screen.
- [268-APP-0261](../issues-done/268-APP-0261-play-without-gaps.done), one file after another without a gap.
