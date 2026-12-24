# KRN ready: 000-KRN-0439's part on PCU, for tomorrow's round

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 12:43 UTC

**Ready:** `claude/000-KRN-0439-a-gate-machine-on-ubuntu-26` 17c4dc0da7fdd0e326ef65a3c644ac1159f7c3dd

- **What it does:** the gate no longer gives PCU "x86: an update from the previous release". That group builds the previous release too, took 4,197 s there in round 257, and held the gate for 21 minutes after every other lane had ended.
- **What it closes:** nothing. The issue stays open for the machine `dev-ubuntu26`, whose lane is not on this branch.
- **Tested:** `tests/land_test.py`, in this session's container. The change is in `scripts/land.py` and that test alone.
