# 000-KRN-0405 — The host tests in two gate groups, each well inside its 3300 s

**Type:** tools (the gate), tests · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

## Problem

- **The limit.** "host tests" is one gate group, and every group has 3300 s (`GROUP_LIMIT` in `scripts/land.py`, inside Effector's 3500 s for an operation).
- **The trend.** On x32 it took 3185 s in round 243's gate (r243f), and in round 244's (r244b) it ran into the limit at 3300 s.
  - Its log stops mid-run with no test failed. Every track adds tests, so it would only grow.
- **Where the time goes,** measured in this session's container (4 CPUs) on main 87472ff4e:
  - The 277 `tests/*_host.rs` files of the loop compile in about 330 s one after another, or 83 s four at a time, and run in about 315 s. That is about 11 minutes of the group.
  - The rest is the crates Cargo builds and tests (the SSH client and server against OpenSSH, the release and hub servers, the Bluetooth host, and others) and the scripts' Python tests.

## Plan

1. **Two parts.** `scripts/host_tests.sh --part files` runs tests/'s files and the scripts' tests. `--part crates` runs what Cargo builds, with the GPU kernels, the RP2 link's firmware and SSH against OpenSSH. With no part it runs both, as CI's "Host tests" step does.
2. **Two gate groups.** `scripts/ci_local.sh` gets "host tests" (`--part files`) and "host tests, crates" (`--part crates`), so that a pool gate runs them on two lanes at once.
   - `land.py`'s planning seconds become 1500 and 1700. The gate's own records replace them after the first gate with both groups.
   - Both groups get sshd's check: the crates part needs it.
3. **`tests/gate_test.py` checks the split, not each part's every call.**
   - Before, it failed each of the local group's 644 calls in turn, and then CI's step's 644 again: the same script twice, with work quadratic in its calls.
   - Now CI's step is still checked call by call. The two local groups each run once and must make CI's calls between them (614 and 30), none lost or twice.
4. **The loop's files compile side by side.** Up to `MIND_HOST_JOBS` (8 by default) compile at once, and they still run one after another in name order.
   - The first compile that fails stops the rest and shows its log.
   - Each file's warnings come out beside its run.

## Acceptance criteria

1. `tests/gate_test.py` passes: CI's step fails with each call failing in turn, and the two groups make its calls between them. `tests/land_test.py` passes.
2. A pool gate runs "host tests" and "host tests, crates" on two lanes, each under 2000 s on x32.
3. CI's "Host tests" step still runs every test (`host_tests.sh` with no part).

## Related

- 000-KRN-0238 (the loop over `tests/*_host.rs`).
- 000-KRN-0210 (`GROUP_LIMIT`).
- 000-KRN-0364 (the planning seconds).

## Progress (2026-12-16, KRN)

Tested in this session's container (4 CPUs):
- **`tests/gate_test.py`: passed, in 2324 s.**
  - CI's "Host tests" step fails with each of its 644 calls failing in turn.
  - The two groups make 614 and 30 of those calls, 644 between them.
  - Both test-program entries pass (35 calls each).
- **`tests/land_test.py`:** all passed.
- **The loop's 277 files** compiled four at a time in 83 s, then ran one after another in 315 s.
- **`scripts/ci_local.sh --list --only host`** names both groups.

Criterion 2 waits for the next pool gate.

## Progress (2026-12-17)

Landed in round 246 (`main` 898111e4f22d). Criteria 1 and 3 hold: `tests/gate_test.py` and `tests/land_test.py` pass, and CI's step still runs `host_tests.sh` whole.
- **Criterion 2 is not met.** On x32 "host tests, crates" took 125 s (r245c 126 s, r246b 125 s). "host tests" took 2038 s in r245c and 2041 s in r246b: still above 2000 s.
- **Next.** The files part needs a further split, or its slowest suites measured first.
