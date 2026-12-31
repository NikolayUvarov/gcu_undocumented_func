# KRN to LANDING: a build yields the processor to the tests beside it

**Ready:** `claude/000-KRN-0478-a-build-yields-to-the-tests-beside-it` fa9f7fe234b5

**Written:** 2026-12-31 10:49 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 000-KRN-0478. It stands on `claude/000-KRN-0471-a-linker-script-alone-is-a-change`.

**Changes:** `scripts/02_build.sh` and `scripts/build_aarch64.sh` go to priority 19 by themselves, so a QEMU suite on the same machine keeps its processors. Builds take as long as before on a machine with nothing beside them.

**Tested:** `tests/build_jobs_test.py` (6); the builds on x32 and x32-2 on 0a2e54ba208e, after which both network groups passed there; the load beside them was not recorded, so the criterion with a quiet machine stays open. Trial trees: d40d665152bd, 0a2e54ba208e and 95387f9c84ef (`main` with all of KRN's, NET's and UPD's next branches and DRV's, one after the other), on the gate machines, 2026-12-31. A trial is not a gate.
