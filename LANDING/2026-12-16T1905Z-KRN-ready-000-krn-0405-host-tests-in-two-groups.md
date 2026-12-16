# KRN ready: 000-KRN-0405, the host tests in two gate groups

**Ready:** `claude/000-KRN-0405-host-tests-compile-side-by-side` 560d475855

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 19:05 UTC · **Concerns:** 000-KRN-0405

**Why:** round 244's gate ran "host tests" into its 3300 s on x32. Round 243's took 3185 s.

**What it changes:**
- **Two parts.** `scripts/host_tests.sh --part files` and `--part crates` run as "host tests" and "host tests, crates", which a pool gate puts on two lanes. Without a part the script runs both, as CI's step does.
- **The loop's files** compile side by side (8 at a time) and still run in order.
- **`tests/gate_test.py`** fails each call in turn in CI's step only, and checks that the two groups make its 644 calls between them (614 and 30).
- **`land.py`** plans 1500 s and 1700 s for the two groups, and gives both sshd's check.

**Tested** in this session's container:
- `tests/gate_test.py`, passed in 2324 s;
- `tests/land_test.py`, all passed;
- the loop's 277 files compiled four at a time in 83 s and ran in 315 s;
- `ci_local.sh --list --only host` names both groups.

**Landing.** It should land first in its round, so that the round's own gate already splits the group.
