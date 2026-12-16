# KRN ready: 205-KRN-0396, memory lent by a task that ends is revoked (ABI 48)

**Ready:** `claude/205-KRN-0396-leases-of-an-ended-owner` ddd16091f8f3

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 16:15 UTC · **Concerns:** 205-KRN-0396 (APP's request, for 205-APP-0195)

**What it changes:**
- **At reap.** When the reaper frees a task that ended, every capability to that task's own memory is removed from every task. Every mapping of that memory elsewhere becomes the borrower's own zeroed pages, as `CAP_REVOKE` would make them. The frames are freed once no CPU can reach them.
- **ABI 48.** `docs/api` and `docs/profile` state the rule. The size budget goes from 8946 to 8970 in a commit of its own.

**Tested** in this session's container, QEMU under TCG, x86-64:
- 4 CPUs: isolation, heap, services and memory, all passed.
- 1 CPU: smp, isolation, heap and services, all passed.
- The new isolation case `L` is among them.
- The kernel builds for x86_64, aarch64 and wasm64.

**Not run here:** the aarch64 suites. The gate runs them.

**Merged into fast-test** in 18c7f744d. There fast-test's ASR mode 9 and this mode 11 are both kept in `tests/isolation_app.rs`, and its budget gets this raise on top of its own.

**Conflicts to expect.** 205-KRN-0398 also raises the budget, by 32 lines. Whichever lands second takes the other's entry: I resolve that in the candidate or re-measure.
