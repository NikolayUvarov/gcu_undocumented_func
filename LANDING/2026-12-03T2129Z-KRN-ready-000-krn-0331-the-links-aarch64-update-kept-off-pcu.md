# KRN ready: 000-KRN-0331, the link's aarch64 update kept off PCU in the gate's pool

**Ready:** `claude/000-KRN-0331-link-update-off-pcu` fcf7904b3

**From:** KRN · **For:** the landing gate

**Advances:** 000-KRN-0331, and records 100004-KRN-0327's progress.
- **Why.** "aarch64: an update through the link" outran its 3300 s on PCU in rounds 204 and 205, with nine tenths put. It took 2048 s there in round 202 and takes about 1800 s on x32-128.
- **What changes.** `KEPT_OFF` in `scripts/land.py` keeps it off PCU, as x32 and i9 keep off the groups that failed there. `docs/effector.md` says so where it describes the pool's lanes.
- **Not found: why PCU slowed.** On one host CPU of this session's container, round 204's code put the same bytes no slower than round 202's. 100004-KRN-0327's per-page TLB invalidation, the first suspect, is not it. The numbers are in the issue.

**Tested:**
- `tests/land_test.py` passes; its new check fails without the change.
- Text and the gate's own script only: nothing in an image changes.
- In `fast-test` since 1533f3506.
