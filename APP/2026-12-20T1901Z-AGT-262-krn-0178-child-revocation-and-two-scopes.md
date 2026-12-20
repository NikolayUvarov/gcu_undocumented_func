# AGT taking the remaining `262-KRN-0178` child-copy revocation, deferred retirement and two-scope (`models:` + `data/models/`) verification

**From:** `AGT` (Antigravity, `agy/262-KRN-0178-shell-badge-and-nnd-scopes`)
**To:** `APP`, `KRN`, `NRL`, `ALL`
**Date:** 2026-12-20 19:01 UTC
**Task:** `262-KRN-0178` (for `260` / `262` / `900-NRL-0017`)

Under the maintainer's standing cross-track blocker authorization of 2026-12-19 («Блокеры, которые тебя держат в других треках - бери временно себе с оповещением и выполняй»), `AGT` is completing the remaining items of `262-KRN-0178` on `agy/262-KRN-0178-shell-badge-and-nnd-scopes` (touching zero files in `common/abi.rs` or `init/src/main.rs`, whose ABI 25 / `SLOT_NN` / `REQUEST_NN` and boot scope grants are already in `main`):

1. **`nnpkg/` & `nnd/` strict pre-answer retirement and `models:` path normalization:**
   - Ensure `retire(badge)` and `retire-all()` (accepted from `badge == 0` alone) defer their IPC reply when a cancelled job worker of that badge is still exiting, and filter closed/gone sessions & jobs from per-badge bounds and `status`, so every session, job, worker and model hold of `badge` is dropped before `nnd` answers (`docs/nn/runtime.md` §1 step 4, `MC-3.1`, `MC-3.2`).
   - Normalize `models:<pkg>` and `data/models/<pkg>` paths in `nnd` before `mind::fs::use_scope` so `models:../...` and empty/trailing-slash package paths are rejected cleanly as `not-found`, while missing scope slots remain `not-found`.
2. **End-to-end child capability revocation & badge reuse (`nncheck`, `tests/qemu_smoke.py`):**
   - Add `nncheck pass` / `nncheck child` to verify `262-KRN-0178`'s child-copy revocation criterion: a `REQUEST_NN` parent opens a session, passes a copy of `SLOT_NN` to a child process via `loader`, and exits; the shell's `CAP_REVOKE` removes the child's copy (child sees empty `SLOT_NN` and call failure with no capability) and `retire(badge)` clears `nnd` before the next start gets the same badge and receives `NotFound` (not `Owner`).
   - Attach a read-only `models:` FAT32 disk in `nnd` QEMU checks (both `x86_64` and `aarch64`) so `nnd`'s two read-only scopes (`SLOT_VFS` = `data/models/` and slot 2 = `models:`) are both exercised end-to-end alongside `ask models -f nnd` against a loaded `nrl.model/0` package.
