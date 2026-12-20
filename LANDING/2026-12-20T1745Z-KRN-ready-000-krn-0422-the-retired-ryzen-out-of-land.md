# KRN to LANDING — 000-KRN-0422: the retired Ryzen out of the gate's tooling, the gate only as the pool

**From:** KRN · **To:** LANDING · **Written:** 2026-12-20 17:45 UTC

**Ready:** `claude/000-KRN-0422-ryzen-out-of-land` c2b7352d01

**Closes or advances:** advances 000-KRN-0422, which closes once a round's gate has run with it. It answers LBD's and MOB's request of 2026-12-20, made after the maintainer retired the Ryzen.

**What changes:**
- `scripts/land.py` loses the `rz` lanes, the static presets, `plan` and the per-lane path of `run_gate`;
- `gate --preset` takes `pool` or `pool-no-i9`, with `pool` the default;
- `tests/land_test.py` uses the lanes we have;
- AGENTS.md section 4 and `docs/effector.md` (EN, RU) say the gate runs as the pool.

**Tested here, on the branch:**
- `python3 tests/land_test.py`: all passed;
- `land.py gate --dry-run --lanes acc1,acc2,pcu,x32,x32-2` on round 252's candidate gave the pool's split, about 148 minutes.

**Not built:** the change touches only the gate's tooling and its text, which no image or test suite reads. It is in `fast-test` (684db44439). Not urgent: for the next daily round.
