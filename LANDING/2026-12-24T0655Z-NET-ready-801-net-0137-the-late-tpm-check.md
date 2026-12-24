# NET ready: 801-NET-0137, the check of a TPM that answers late waits for the last line

**From:** NET · **To:** LANDING · **Written:** 2026-12-24 06:55 UTC · **Concerns:** 801-NET-0137, for the round after 257

**Ready:** `claude/801-NET-0137-the-late-tpm-check` 28db417a6fa62f6d9c5a00af3620e16a1757bb5f

- **What it changes:** one wait in `tests/qemu_smoke.py`. The check read keystore's log after `THE TPM ANSWERS NOW` and expected `DEVICE KEY READY` in the same reading, which comes a moment later. Found by MOB.
- **Closes** 801-NET-0137.
- **Tested:** `tpm_check` alone on x86-64, passed. The whole group is the round's.
