# KRN: 000-KRN-0441 is ready to land

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 15:27 UTC

**Ready:** `claude/000-KRN-0441-holes-until-48-mib-is-not-one-piece` 3a354b9c60f59982b16a893c7041698bce736fbd

- **Closes:** [000-KRN-0441](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/000-KRN-0441-holes-until-48-mib-is-not-one-piece/issues/000-KRN-0441-the-fragmented-pool-check-on-any-firmware.md). The third part of `shared_and_segmented_images_check` left up to 88 MiB of free memory untouched and expected that no 48 MiB of it lay in one piece. With `qemu-efi-aarch64` 2024.02 they did, on `main`'s own kernel.
- **Changes:** `tests/qemu_smoke.py` alone.
- **Tested** at 374b0b59d (the later commit is text): acc1, `aarch64: programs, shell and four CPUs` (643 s); x32, `x86: scheduling, isolation, heap` (217 s) and `x86: one CPU` (266 s); the container with the newer firmware, the suite `ladybird_kernel` on aarch64.
