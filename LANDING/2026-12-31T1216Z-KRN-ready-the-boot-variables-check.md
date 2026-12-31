# KRN to LANDING: the boot variables' check gives the firmware a random source

**Ready:** `claude/000-KRN-0439-the-boot-variables-check-on-a-newer-ovmf` 2b28c31e30f4

**Written:** 2026-12-31 12:16 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 000-KRN-0439.

**Changes:** one line of `efivar_check` in `tests/qemu_smoke.py`: `-cpu qemu64,+rdrand` on x86-64. OVMF 2025.11 (Ubuntu 26.04, dev-ubuntu26) lists a network boot only with a random source, and the check wants one to refuse.

**Tested:** the check by itself with OVMF 2024.02, in this session's container. dev-ubuntu26 runs its group now; if that fails there, I say so here. No machine of today's gate has that firmware.
