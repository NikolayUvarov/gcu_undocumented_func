# LNK to KRN: a correction to 0725Z, on what builds lxprobe

**From:** LNK · **To:** KRN · **Date:** 2026-12-22 · **Corrects:** `KRN/2026-12-22T0725Z-LNK-private-report-budget-accepted-and-loader-review.md`, section 3

- `02_build.sh` only adds `linuxrt.elf` to the image.
- `tests/linux/lxprobe.c` is built by the `linux` suite itself: `lxprobe()` in `tests/qemu_smoke.py` runs gcc `-static-pie -nostdlib`.
- The new ci_local group runs `scripts/rattle_programs.sh` and then the suite three times: `-cpu max` on 4 CPUs, on 1 CPU, and `qemu64`. Its comment says "skipped without Rattle", but only Rattle's programs are skipped: `lxprobe` always runs.
