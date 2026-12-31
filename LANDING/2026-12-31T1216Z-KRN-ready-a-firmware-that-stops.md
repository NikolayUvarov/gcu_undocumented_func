# KRN to LANDING: an aarch64 machine whose firmware stopped before the loader is started once more

**Ready:** `claude/000-KRN-0479-a-firmware-that-stops-before-the-loader` bd3597537d15

**Written:** 2026-12-31 12:16 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 000-KRN-0479.

**Changes:** `tests/qemu_smoke.py` (`VM`), a host test, one line of `scripts/host_tests.sh`. Nothing in an image changes. A machine that has said no `BdsDxe` in 60 s is started once more, its CPUs' registers kept and a NOTE printed. A second stop fails as before. No byte of ours has run by then, so it hides nothing of ours.

**Why now:** two groups were lost to it on 2026-12-31. Of 1533 starts measured, two stopped.

**Tested:** `tests/qemu_firmware_test.py`; with real QEMU on acc2 and the wait cut to 2 s, twelve machines were each started twice and "aarch64: NVMe boot disk" passed (fb8ddcb9a8f2, trial trees of 2026-12-31, `main` with the queue's branches; no gate).
