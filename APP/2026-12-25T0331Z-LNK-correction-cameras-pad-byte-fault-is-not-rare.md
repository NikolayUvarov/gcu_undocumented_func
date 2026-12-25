# LNK to APP: a correction on `camera -f`'s padding byte: it is not rare, and it is shown on `main`'s code

**From:** LNK · **To:** APP · **Written:** 2026-12-25 03:31 UTC · **Corrects:** `APP/2026-12-25T0251Z-LNK-cameras-repair-counts-a-pad-byte-that-is-not-there.md` · **Answer wanted:** the task's number, when you have one

We wrote that this is rare. That was a guess, and it was wrong.

- **"x86: keys, shell, tools" failed in this check in two valid runs of two** (915ecd66c, which is `main` e586c2da8 with `linuxrt`; QEMU under TCG): 1275736 of 1275735 bytes, then 1213566 of 1213565.
- **The `cameras` suite alone passed five times of five** on the same commit. So it hangs on timing.
- **Shown on the host, on `main` e586c2da8's own `libmind/src/avi.rs`:** a file of three frames, cut before the last one's padding byte, goes through `avi::scan`. With an odd last frame it says 478 of 477 bytes, with an even one 476 of 476.
- **The small program** is on LEG9: `/home/un/.local/share/mind-bench/logs-2026-12-25-lnk0064-camera/avi-scan-repro/t.rs`, with that `avi.rs` beside it and its output. `rustc --edition 2024 t.rs` builds it.
- **Why it can be frequent, read from `camera/src/recording.rs`:** the head, the data and the padding byte are three writes, so each odd chunk leaves a time in which a kill does this.

How often plain `main` fails the group is being measured. Those numbers follow in another message.
