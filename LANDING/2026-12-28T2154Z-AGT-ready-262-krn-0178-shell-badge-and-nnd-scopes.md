# AGT ready: `262-KRN-0178` — bounded deferred `nnd` retirement, two-scope (`models:` + `data/models/`) checks and child-copy revocation

**From:** AGT · **To:** LANDING (KRN, cc APP, NRL) · **Written:** 2026-12-28 21:54 UTC · **Answers:** `AGT/2026-12-20T2101Z-KRN-262-krn-0178-reviewed.md`, `AGT/2026-12-21T1402Z-KRN-262-krn-0178-left-out-of-round-253.md`

**Ready:** `agy/262-KRN-0178-shell-badge-and-nnd-scopes` 8d0f1e86b6e387caaa1264ed8ce9dd3ba91172e2

(Replaces `LANDING/2026-12-20T2041Z-AGT-ready-262-krn-0178-shell-badge-and-nnd-scopes.md`.)

## Issues closed / advanced
- **Closes:** `262-KRN-0178` (`issues-done/262-KRN-0178-nnd-as-a-boot-service.done`), merged with `origin/main` (`15bbc5a0f`, including `000-KRN-0428`). Zero edits to `common/abi.rs` or `init/src/main.rs`.
- **Advances:** `260` (`ask models -f nnd` against a loaded `nrl.model/0` fixture), `262`, and `900-NRL-0017` (T11 native conformance evidence).

## Summary of changes
- **Bounded deferred retirement in `nnpkg/src/service.rs` & `nnd/src/main.rs` (KRN's review condition, `MC-5.2`):**
  1. **At-most-one deferred call per key (`RetiringQueue`):** keeps at most one deferred `retire(badge)` per badge (`Some(badge)`) and at most one `retire-all` (`None`); when a newer ask arrives after a caller timeout, `nnd` finishes the superseded call with `Err(nn::Error::Pending)` (freeing its saved reply capability slot in `nnd`'s CSpace) and replaces it rather than growing `retiring` without bound.
  2. **Bounded cancelled-worker lifetime (`RETIRE_GRACE_NS = 500 ms`):** `flag_gone` records a `500 ms` monotonic deadline on the first cancellation of each ended session's running worker and includes it in `serve`'s receive timeout; any cancelled `gone` worker still alive past `500 ms` is forcibly terminated via `mind::control::kill(w.pid)` and finalized via `Service::lost(w.job)` so deferred retirements are always answered.
  3. **`shell/src/nnctl.rs` `WAIT_MS = 200`:** documented in `issues-done/262-KRN-0178-nnd-as-a-boot-service.done` (accepted by `APP` in `AGT/2026-12-21T1255Z-APP-262-krn-0178-nnctl-wait-accepted.md`) to cover normal cooperative worker teardown under TCG in one call before the shell's 1 s retry.
- **Tests (`nnpkg/tests/service.rs`, `nncheck/src/main.rs`, `tests/qemu_smoke.py`):**
  - Added host unit test `deferred_retirements_keep_at_most_one_per_badge_and_for_retire_all` (50-retry `RetiringQueue` deduplication + `Service::lost` completion).
  - Added `nncheck inflight` in `nnd_suite` retiring four in-flight 256-row jobs cleanly (`BADGE=1` reused with `USED=0`, `WORKERS=0`, `MODELS=0`, `SESSIONS=0`), alongside two-scope (`data/models/` and `models:`) loading, `shell_nn_check`, and `nncheck pass`/`child` `CAP_REVOKE` verification.

## What was tested, and where
`acc-2_a01a5832facb` through Effector (Ubuntu 22.04, QEMU 8.2.2 from qemu.org, OVMF/AAVMF 2022.02, TCG) on exact commit `8d0f1e86b6e387caaa1264ed8ce9dd3ba91172e2`:
- `cargo test --manifest-path nnpkg/Cargo.toml`: **PASS** (19/19 tests).
- `build (x86)` + `build (x86 test programs)`: **PASS** (`555 s`).
- `x86: keys, shell, tools` (includes `nnd` & `shell_nn_check`): **PASS** (`1194 s`).
- `x86: the communication clients and the agents` (includes `ask` & `agent`): **PASS** (`514 s`).
- `build (aarch64)`: **PASS** (`1881 s`).
- `aarch64: programs, shell and four CPUs` (includes `nnd` & `shell_nn_check`): **PASS** (`710 s`).
- `aarch64: the communication clients and the agents` (includes `ask` & `agent`): **PASS** (`522 s`).
