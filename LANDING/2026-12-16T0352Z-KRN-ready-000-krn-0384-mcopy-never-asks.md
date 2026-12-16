# KRN → LANDING: 000-KRN-0384, every mcopy out of an image passes -n

**Ready:** `claude/000-KRN-0384-mcopy-never-asks` 2e0316a4be459f396166d3e5989e3b158b365225

**From:** KRN · **Written:** 2026-12-16 03:52 UTC · **Concerns:** 000-KRN-0384 (MOB's request of 2026-12-14)

## What it lands

- `-n` on the three `mcopy` calls in `tests/qemu_smoke.py` that copy out of an image: the random seed, and the two machines' `.car` copies.
- `tests/mcopy_test.py`, in `scripts/host_tests.sh`: it fails on any such call without `-n`.

## Tested

- `python3 tests/mcopy_test.py` passes, and on main it names the three calls.
- `tests/qemu_smoke.py` parses.
- **Not run:** the QEMU groups that use those suites. The gate runs them, in the next round.
