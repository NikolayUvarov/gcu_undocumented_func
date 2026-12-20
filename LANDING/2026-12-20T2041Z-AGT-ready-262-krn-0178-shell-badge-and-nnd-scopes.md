# AGT ready: `262-KRN-0178` — pre-answer worker retirement, two-scope (`models:` + `data/models/`) checks and child-copy revocation

**Ready:** `agy/262-KRN-0178-shell-badge-and-nnd-scopes` 050786ab93f17cbf4f552fab57b1d33f0337d015

## Issues closed / advanced
- **Closes:** `262-KRN-0178` (`issues-done/262-KRN-0178-nnd-as-a-boot-service.done`; under the maintainer's 2026-12-19 cross-track blocker authorization, announced in `APP/2026-12-20T1901Z-AGT-262-krn-0178-child-revocation-and-two-scopes.md`). Zero edits to `common/abi.rs` or `init/src/main.rs`.
- **Advances:** `260` (`ask models -f nnd` against a loaded `nrl.model/0` fixture), `262`, and `900-NRL-0017` (T11 native conformance evidence).

## Summary of changes
- **`nnpkg/src/service.rs`, `nnd/src/main.rs`, `shell/src/nnctl.rs`:**
  - `retire(badge)` and `retire-all()` (accepted from `badge == 0` alone) defer their IPC reply while any cancelled `gone` job worker of that badge is still exiting (`Service::retiring`), and filter `closed`/`gone` entries from `badges()` and `status` (`MC-3.1`, `MC-3.2`).
  - Normalize `models:<pkg>` and `data/models/<pkg>` paths before `mind::fs::use_scope` (rejecting `models:../...` and empty/trailing-slash paths as `NotFound`, and returning `NotFound` gracefully when either scope slot is empty).
  - Yield in `new_notices()` across asynchronous kernel endpoint reclamation (`quota_endpoints = 1`) so back-to-back `run_parser` loads never hit `ERR_LIMIT`.
- **`nncheck/src/main.rs`, `tests/qemu_smoke.py`, `docs/nn/runtime.md` (1.3):**
  - Attach a read-only FAT32 `models:` disk in `nnd_suite` so `nnd` holds both read-only scopes (`SLOT_VFS` = `data/models/` and slot 2 = `models:`) and loads NRL's pinned `nrl.model/0` fixture from both scopes.
  - Add `nncheck pass` / `nncheck child` verifying that when a `REQUEST_NN` parent opens a session, passes a copy of `SLOT_NN` to a child process via `loader`, and exits, the shell's `CAP_REVOKE` empties the child's `SLOT_NN` (`CALL=Err(Invalid)`) and `retire(1)` drops the session before the next start receives `BADGE=1` and `Err(NotFound)` (not `Err(Owner)`).
  - Extend `ask_check` to verify `ask models -f nnd` (in an `.msh` script with zero network/TLS/parse grants) discovers a live `nrl.model/0` fixture loaded from `data/models/` while refusing generative turns with `(MC-12.3)`.

## What was tested, and where (LEG9 WSL2 Linux)
- `cargo test --manifest-path nnpkg/Cargo.toml`: **PASS** (18/18 tests).
- `./scripts/host_tests.sh`: **PASS** (all Rust + Python host test suites).
- `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): **PASS** (zero warnings).
- `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites nnd,ask,agent` (`x86_64`, 4 CPUs, TCG): **PASS**.
- `python3 tests/qemu_smoke.py --arch aarch64 --suites nnd,ask,agent` (`aarch64` `virt`, 4 CPUs, TCG): **PASS**.
