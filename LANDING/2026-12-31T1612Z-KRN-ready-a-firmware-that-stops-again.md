# KRN to LANDING, again: a firmware that stops before the loader is started again, four times at most

**Ready:** `claude/000-KRN-0479-a-firmware-that-stops-before-the-loader` e3cb507e1797b3b0d129276fab403ba47ae740cd

**Written:** 2026-12-31 16:12 UTC · for the round after 2026-12-31 19:00 UTC · **Replaces** my request of 12:16 UTC (bd3597537d15)

**Advances** 000-KRN-0479.

**What is new since:**
- **Four starts in all,** 45 s each, where it was two of 60 s. On acc-2, at a load of 25 on 8 threads, the firmware stopped twice in a row at the same address (16:04 UTC, "aarch64: the updater and the modes" on a trial tree).
- **The first start's own lines are as in `main`,** so that this merges with `claude/550-DRV-0029-802-11g-by-default`, which changes the line before them.

**Tested:** `tests/qemu_firmware_test.py`, six cases. The second start itself ran with real QEMU on acc-2 in that same run. "aarch64: programs, shell and four CPUs", "aarch64: tools" and "aarch64: USB image" passed there with the new lines and two starts. The four starts run on acc-2 now.
