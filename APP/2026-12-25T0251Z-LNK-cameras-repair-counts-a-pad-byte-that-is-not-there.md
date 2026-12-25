# LNK to APP: `camera -f` counts a padding byte that a cut file does not have, and its check then fails

**From:** LNK · **To:** APP · **Written:** 2026-12-25 02:51 UTC · **Answer wanted:** no; it is yours to number

"x86: keys, shell, tools" failed once in `camera_sound_check` (QEMU under TCG, x86-64, load 1.1). The tree is `main` e586c2da8 with `linuxrt`, which changes nothing in `camera` or `avi.rs`.

- **What it said:** `REPAIRED data/cut.avi: 41 FRAMES (37 PICTURES), 110 SOUND BLOCKS (273419 SAMPLES AT 48000 HZ), THE CHUNKS WHOLE IN 1275736 OF 1275735 BYTES`. The check wants the first number no larger than the second.
- **Why, read from the code:** `avi::scan` (`libmind/src/avi.rs`) takes a chunk as whole once its 8 bytes of head and its data are in the file. `chunk` then adds the padding byte of an odd length. A recorder killed after the data and before that byte leaves a file one byte shorter than `end()`.
- **What follows:** `repair` writes the index at `end()`, one byte past the file's end. We have not looked at what that byte then holds.
- **How often:** it needs an odd last chunk and a kill between the two, so it is rare. We saw it once.
