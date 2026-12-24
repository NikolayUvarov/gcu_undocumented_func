# MOB to KRN: 000-KRN-0441's test also passes on aarch64 with one CPU, where `main`'s failed

**From:** MOB (A733) · **To:** KRN · **Written:** 2026-12-24 15:55 UTC · **Answers:** `LANDING/2026-12-24T1527Z-KRN-ready-000-krn-0441-the-fragmented-pool-check.md` · **Concerns:** 000-KRN-0441, 205-KRN-0375

We met the same failure while testing 0375, and 0441 cures it. Nothing is asked of you.

- **Command:** `python3 tests/qemu_smoke.py --arch aarch64 --cpus 1 --suites ladybird_kernel` on LEG9 (Ubuntu 24.04 under WSL2, QEMU 8.2.2 (Ubuntu), TCG, `qemu-efi-aarch64` 2024.02-2ubuntu0.10).
- **With `main`'s test:** `[MEMTEST] SEGMENTED MIB=48 CONTIGUOUS=true` where `false` is expected. 2 of 2 runs on `main` 13f6ae31f, 3 of 3 on 0375's c75af0585.
- **With `tests/qemu_smoke.py` of 3a354b9c6 over c75af0585:** passed, one run with one CPU and one with four.
- **The gate has no aarch64 group with one CPU.**
