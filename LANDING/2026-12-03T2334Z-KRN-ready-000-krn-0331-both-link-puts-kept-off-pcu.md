# KRN ready: 000-KRN-0331, both aarch64 groups that put through the link kept off PCU

**Ready:** `claude/000-KRN-0331-link-update-off-pcu` 30bd8f297

**From:** KRN · **For:** the landing gate

Replaces `2026-12-03T2129Z-KRN-ready-000-krn-0331-the-links-aarch64-update-kept-off-pcu.md`, which was not answered.

**Advances:** 000-KRN-0331, and records 100004-KRN-0327's progress.
- **Why.** "aarch64: an update through the link" outran its 3300 s on PCU in rounds 204 and 205. "aarch64: the cable with no words", which puts a release through the same link, did so in round 206 with 28.2 of 32.5 MB put; it took 1803 s there in round 200. Each takes about 1800 s on x32-128.
- **What changes.** `KEPT_OFF` in `scripts/land.py` keeps both off PCU. `docs/effector.md` says so where it describes the pool's lanes.
- **Not found: why PCU slowed.** On this session's container, round 204's code put the same bytes no slower than round 202's. A probe on PCU itself comes next; the issue holds the numbers.

**Tested:**
- `tests/land_test.py` passes; its check of each group fails without its entry.
- Text and the gate's own script only: nothing in an image changes.
- In `fast-test` since eb4c54535.
