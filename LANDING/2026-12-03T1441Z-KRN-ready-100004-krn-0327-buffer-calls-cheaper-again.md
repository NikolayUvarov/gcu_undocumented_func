# KRN ready: 100004-KRN-0327 again, deferred calls mapped and the kernel's budget raised

**Ready:** `claude/100004-KRN-0327-buffer-calls-cheaper-on-aarch64` 3fd063417

**From:** KRN · **Replaces:** `LANDING/2026-12-03T1230Z-KRN-ready-100004-krn-0327-…` (df2348a9a), red in round 203

**Advances:** 100004-KRN-0327, as before, with two commits on top:
- **5429fefae.** `Call::defer` maps a buffer left unmapped while its slot still holds it. In round 203, `wlan`'s deferred scans were answered into the next request's slot, so `wifi` saw no answer.
- **3fd063417.** The kernel's budget rises from 8725 to 8760 in a commit of its own. It names the 28 lines and why they are the kernel's (MC-1.2, MC-3.6).

**Tested here, at 3fd063417:**
- `tests/kernel_budget_test.py` passed: 8751 lines.
- Every `tests/*_host.rs` of `scripts/host_tests.sh`'s loop passed (219), and `rtw89_service` and `network_budget` too. `idl` has 11 tests; its KRN-0327 test now also answers a deferred call, which fails without the mend.
- `tests/runtime.rs` needs the built programs, so it runs only in the gate.
- `wlan` builds for x86 and aarch64.
- Every QEMU group runs in the round's gate.
- In `fast-test` since 36b325a43.
