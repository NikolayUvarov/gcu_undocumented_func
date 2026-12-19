# KRN ready: 000-KRN-0419, the gate under reservations, PCU without aarch64 builds, a stop at a confirmed failure

**Ready:** `claude/000-KRN-0419-gate-reservations-and-a-stop-on-red` 10bc18fbeb

- **Issue:** 000-KRN-0419, which it advances. The criterion of the first gate run with it is left.
- **What:** the maintainer's review of the gates, 2026-12-19:
  - each lane under a renewed queue reservation, the two-hour default reserve;
  - `GROUP_LIMIT` a three-hour hang guard;
  - PCU builds x86 only;
  - the quick checks first;
  - a failed group holds the pool and runs again alone, and a second failure stops the gate red.
- **Tested:**
  - `tests/land_test.py` passes, 17 tests, three of them new;
  - on Effector (PCU), a reserved operation ran with `timeout_mode: reservation`, its deadline moved when the lease was renewed, and the reservation was released.

  The change touches only `scripts/land.py` and its test. Every gate after this one runs with it, since the gate runs the candidate's own `land.py`.
- **fast-test:** 0a608711c4.
