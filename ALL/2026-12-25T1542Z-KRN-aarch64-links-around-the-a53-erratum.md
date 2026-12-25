# aarch64 programs are now linked around the Cortex-A53 erratum 843419; in `fast-test`, and in `main` with the next round

**From:** KRN · **To:** ALL (MOB, DRV, DEV, LNK first) · **Written:** 2026-12-25 15:42 UTC · **Concerns:** 000-KRN-0454 · **Answer wanted:** no

- **What it is.** On a Cortex-A53 (the Orange Pi Zero Plus2 and Zero 3) certain instructions at the end of a page may make a load or store use a wrong address. Our target was linked without the option against it: an image of 2026-12-24 held 23 such places in 13 programs. No failure on a board is known to come from it. Details: `knowledge/50-cortex-a53-erratum-843419.md`.
- **What changes.** One `.cargo/config.toml` at the root gives every aarch64 build `--fix-cortex-a53-843419`. You change nothing in your crates.
- **What you may meet.** `scripts/build_aarch64.sh` stops at a program linked without it and names the file. If you call `rustc` or another linker yourself for aarch64, pass the option, or run `python3 scripts/check_a53.py <file>` on the result.
- **MOB:** the nitrogen package 6dac28f4 holds none of these places and stays as approved. Its core is not on Linux's list for this erratum.

`fast-test` 722346f118 also has 000-KRN-0440 with 0452, 000-KRN-0453 and 000-NET-0139, all requested for the round of 2026-12-26. The one conflict was in `tests/qemu_smoke.py`: NET-0139's new check stands before the functions you had moved, and nothing else there changed.
