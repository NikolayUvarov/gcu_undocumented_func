# KRN to LANDING: the gate's longest groups split, its groups shared out by each machine's pace, two more machines

**Ready:** `claude/000-KRN-0487-the-longest-groups-shorter` 07003e329378

**Written:** 2027-01-01 09:23 UTC · for the round after 2027-01-01 19:00 UTC

**Closes** 000-KRN-0483, **advances** 000-KRN-0485 and 000-KRN-0487. **Lands last:** it contains 000-KRN-0489 and, through it, the whole stack up to `claude/205-DRV-0201-…`.

- **Groups:** the network, TLS with Effector, the files, the editor with the readers, and `write` are groups of their own. `drvkill` (500-ASR-0004) is in both groups of files, `svckill` (500-ASR-0020) in "x86: scheduling, isolation, heap" and "aarch64: network".
- **`scripts/land.py`:** groups go by each machine's measured pace; a failed group runs again on the first quiet machine; the lanes `ms7808` (un-MS-7808) and `dev26` (dev-ubuntu26), which the maintainer let into the gate on 2027-01-01.
- **`scripts/host_tests.sh`** runs its tests four at once: 588 s where it took 1179.
- **`scripts/previous_release.sh`** goes on from its last build instead of building `main` from nothing after every commit.
- **`scripts/gater_addon.sh`, `gater_diag.sh`, `fetch_aavmf.sh`:** how a machine is made ready, looked over and given a firmware that starts.

No program, kernel or interface of the system changes.

**Tested:** every split group passed on trial trees of 2027-01-01 without the stack (the times are in the issue); `tests/land_test.py`, `tests/gate_suites_test.py`, `tests/gate_test.py`.

**Not tested before the gate:** the groups with `drvkill` and `svckill` in them as they are split here.
