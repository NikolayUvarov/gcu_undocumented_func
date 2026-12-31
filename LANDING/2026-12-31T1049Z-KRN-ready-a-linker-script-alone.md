# KRN to LANDING: a program whose linker script alone changed is linked again

**Ready:** `claude/000-KRN-0471-a-linker-script-alone-is-a-change` e7810310b6b7

**Written:** 2026-12-31 10:49 UTC · for the round after 2026-12-31 19:00 UTC

**Closes** 000-KRN-0471.

**Changes:** `scripts/build_jobs.sh` and the two build scripts. Nothing in an image changes.

**Tested:** `tests/build_jobs_test.py`; all three builds, with the clean tree after them, on x32, and the x86 ones on acc1, the aarch64 one on acc2. Trial trees: d40d665152bd, 0a2e54ba208e and 95387f9c84ef (`main` with all of KRN's, NET's and UPD's next branches and DRV's, one after the other), on the gate machines, 2026-12-31. A trial is not a gate.
