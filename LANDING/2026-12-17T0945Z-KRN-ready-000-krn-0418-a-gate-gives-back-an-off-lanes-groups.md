# KRN ready: 000-KRN-0418, a gate started again gives back the groups of a lane that is off

**Ready:** `claude/000-KRN-0418-pool-gives-back-an-off-lanes-groups` e35e8b4dc8

- **Issue:** 000-KRN-0418 (opened in this commit).
- **What:** `Gate.pool` keeps from the record of taken groups only the lanes of this gate. Round 249b reused r249's record, and the group acc1 had taken there ran alone after the pool.
- **Tested:** `tests/land_test.py` passes, with the new case (a gate started again without acc1 runs its groups on the others). The change touches only `scripts/land.py` and its test.
- **fast-test:** 50e903f778.
