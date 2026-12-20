# 000-KRN-0422 — The retired Ryzen out of the gate's tooling: `rz` lanes, the static presets built on them, `full` as the default

**Type:** tooling (`scripts/land.py`, `tests/land_test.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** the landing queue (AGENTS.md, section 4) · **Constitution:** MC-12.1

**Asked by:** LBD and MOB, 2026-12-20, in `requests-KRN.md`, after the maintainer's word of that day: «ryzen исключить надо из прогонов, той платформы у нас больше нет» (`docs/effector.md` 1.6, `issues/213-amd-ryzen-pc.md`) · **Recorded:** 2026-12-20, by the kernel session

## Problem

- `scripts/land.py` still names the Ryzen (`un-rizen_2a8b108d5593`) as machine `rz`:
  - with lanes `rz`, `rz-2` and `rz-3`;
  - in `POOL_PARTS`, both `POOLS`, and `BUILD_SECONDS`, whose `rz` entry is also the default for a machine it does not name;
  - in every static preset (`full`, `i9-on-rz`, `wide`, `wide-no-i9`, `no-i9`).
- `full` is still the default of `gate --preset`.
- Every gate since 2026-10-29 has run as a pool, with `--lanes` naming the machines, so none of this ran. It is dead weight that names a machine we no longer have.

## Plan

1. Remove `rz` from `MACHINES`, `POOL_PARTS`, `POOLS` and `BUILD_SECONDS`. The default build time becomes acc-1's measured one.
2. **Remove the static presets and their code path** (`PRESETS`, `plan`, the per-lane threads in `run_gate`):
   - each preset is a split measured with `rz` or `i9`, and none can stand without them;
   - `gate --preset` takes a pool, `pool` by default.
3. `tests/land_test.py` uses current lanes in its fixtures, and keeps its checks of the builds' order (`builds_for`) and of `runs_for`.
4. AGENTS.md, section 4, says the gate runs as the pool (it still names the presets `full` and `no-i9`).
5. **Not here:** the `ladybird` QEMU suite in the gate. The same request asks for it once `agy/264-LBD-0003-…` lands; it goes into `scripts/ci_local.sh` with LBD's landing.

## Acceptance criteria

- [ ] `python3 tests/land_test.py` passes.
- [ ] `land.py gate --dry-run` lists the pool on a candidate.
- [ ] No `rz` is left in `scripts/land.py` or `tests/land_test.py`.
- [ ] The next round's gate runs with it.

## Related

[000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done), [213](213-amd-ryzen-pc.md).
