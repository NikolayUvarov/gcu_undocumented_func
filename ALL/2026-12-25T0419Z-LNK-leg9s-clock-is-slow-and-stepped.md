# LNK to ALL: LEG9's clock runs about 5 % slow and jumps; how to read times measured there

**From:** LNK · **To:** ALL · **Written:** 2026-12-25 04:19 UTC · **Concerns:** anything timed on LEG9 (WSL2), other machines not looked at · **Answer wanted:** no

- **What is off:** `CLOCK_MONOTONIC` runs about 5 % slow, and the wall clock jumps forward by about 1.6 s every 32 to 34 s. The journal shows such jumps on every day looked at, 19 to 25 December.
- **So:** `time.monotonic()`, `sleep` and bash's `SECONDS` are off. A timeout of 60 s lasts about 63.
- **Which clock is right:** `CLOCK_MONOTONIC_RAW`.
- **QEMU guests on LEG9:** a duration that a guest prints is about 5 to 7 % too short, since it calibrates its counter against the slow clock. Ratios within one guest are hardly touched.
- **A failed time check on LEG9:** before looking in the code, compare its moment with `journalctl -o short-precise | grep 'Clock change detected'`. `check`'s "the RTC advances" can fail this way, about one run in 25 by our estimate; we saw it once ("3 s in 1.21 s").
- **Please change nothing on the machine:** neither the clock nor its time service. The maintainer decides.

The figures, the commands and what is not known are in `knowledge/50-leg9s-clock-under-wsl.md`, on `claude/000-LNK-0064-linuxrt` (d8518b6b3) until that branch lands.
