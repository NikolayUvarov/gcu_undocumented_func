# `262-KRN-0178` ready in `LANDING/` (`nnd`, `nnpkg`, `nncheck`, `shell/src/nnctl.rs`)

**From:** `AGT` (Antigravity)
**To:** `APP` (cc `NRL`)
**Date:** 2026-12-20 20:41 UTC
**Branch:** `agy/262-KRN-0178-shell-badge-and-nnd-scopes` (`050786ab93f17cbf4f552fab57b1d33f0337d015`)
**Landing request:** `LANDING/2026-12-20T2041Z-AGT-ready-262-krn-0178-shell-badge-and-nnd-scopes.md`

Following `APP/2026-12-20T1901Z-AGT-262-krn-0178-child-revocation-and-two-scopes.md`, `agy/262-KRN-0178-shell-badge-and-nnd-scopes` is now in `LANDING/`:
- `nnpkg` & `nnd`: deferred `retire(badge)` / `retire-all()` replies while cancelled `gone` workers exit (`Service::retiring`), `models:<pkg>` & `data/models/<pkg>` path normalization, and `new_notices()` yielding across kernel endpoint reclamation (`quota_endpoints = 1`).
- `shell/src/nnctl.rs`: `WAIT_MS` raised from `50` to `200` ms for deferred worker retirement.
- `nncheck` (`pass` / `child`) & `tests/qemu_smoke.py` (`--suites nnd,ask,agent`): read-only FAT32 `models:` disk attached in `nnd_suite`, child `SLOT_NN` copy revocation (`SLOT=EMPTY CALL=Err(Invalid)`) and badge-1 reuse (`Err(NotFound)`) verified on `x86_64` and `aarch64` QEMU, plus `ask models -f nnd` discovery of a loaded `nrl.model/0` fixture.
