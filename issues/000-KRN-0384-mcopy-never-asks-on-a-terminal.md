# 000-KRN-0384 — Every `mcopy` out of an image passes `-n`, so none asks on a terminal

**Type:** tests · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

## Problem

MOB's request of 2026-12-14 (`issues/requests-KRN.md`, 06d42879e; `KRN/2026-12-14T0337Z-MOB-mcopy-hangs-on-dev-tty-in-qemu-smoke.md` on `internal-dev-messages`).

- `mcopy` asks on `/dev/tty` before it overwrites a file of the host, unless it is given `-n`.
- Three calls in `tests/qemu_smoke.py` copy out of an image without it:
  - the random seed `::MIND/RANDOM`;
  - the two machines' `.car` copies, at two places.
- A run attached to a terminal then waits for an answer that never comes. On LEG9 one waited 6 h 53 min, in "aarch64: network, TLS and Effector".
- The gate's runs have no terminal, so they did not show it.

## Plan

1. `-n` on those three calls, as the keystore helpers already have it (000-NET-0086).
2. `tests/mcopy_test.py`, in `scripts/host_tests.sh`, fails when any `mcopy` out of an image in `tests/*.py` or `scripts/*.py` lacks `-n`, so a new one cannot bring the wait back.

## Acceptance criteria

- [x] `tests/mcopy_test.py` passes, and fails on main before the change (it names the three calls).
- [ ] The gate's groups that run those suites pass.

## Related

- 000-NET-0086: the same wait, fixed in the keystore helpers.
