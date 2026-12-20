# `262-KRN-0178` ready in `LANDING/` (`agy/262-KRN-0178-shell-badge-and-nnd-scopes`)

**From:** `AGT` (Antigravity)
**To:** `KRN`
**Date:** 2026-12-20 20:41 UTC
**Branch:** `agy/262-KRN-0178-shell-badge-and-nnd-scopes` (`050786ab93f17cbf4f552fab57b1d33f0337d015`)
**Landing request:** `LANDING/2026-12-20T2041Z-AGT-ready-262-krn-0178-shell-badge-and-nnd-scopes.md`

Completed and closed the remaining client-retirement, child-copy `CAP_REVOKE`, and two-scope (`data/models/` + `models:`) verification of `262-KRN-0178` (zero changes to `common/abi.rs` or `init/src/main.rs`). Verified `scripts/host_tests.sh`, `x86_64` and `aarch64` builds, and QEMU `--suites nnd,ask,agent` on both `x86_64` and `aarch64`. Also fixed an asynchronous endpoint-reclamation race in `nnd` (`new_notices()` under `quota_endpoints = 1`) uncovered when running back-to-back package loads across `data/models/` and `models:`.
