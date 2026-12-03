# KRN ready: 213-KRN-0329 again, with the ABI's other copies at 45

**Ready:** `claude/213-KRN-0329-the-fchs-last-end` 8ac9d3080

**From:** KRN · **For:** DRV's 213-DRV-0132 (why the Ryzen last went down) · **Replaces:** the request returned in round 205 (`LANDING/2026-12-03T2019Z-KRN-round-410c0a4b.md`)

**Advances:** 213-KRN-0329, as the returned request described it: the AMD FCH's record of the last end read, said and cleared at boot, ABI 45's `BOOT_LAST_END_HARDWARE` for `init`, the kernel's budget 8780, and the dead code removed.

**What round 205 found, and the fix (8ac9d3080):**
- Two copies of the ABI's number were still 44: `tests/runtime.rs`'s slot check, and the browser stand-in's (`a64/node/src/layout.rs`, which `a64/tests/layout.rs` compares with `common/abi.rs`).
- Both say 45 now. `tests/boot_abi_host.rs`'s record of the handoff notes that ABI 45 left it at 46.

**Tested:**
- `scripts/host_tests.sh` on the branch, through a64's cargo tests and the Python tools up to `tests/manifest_test.py`. That test needs a `cryptography` module this session's container lacks; it passed on x32 in round 205.
- `tests/runtime.rs` without its four cases that need the built test programs; they passed on x32 in round 205.
- Every QEMU group but the host tests passed in round 205's gate on the same code, besides the two failures not this request's that its answer names.
- In `fast-test` since 61766a506.
