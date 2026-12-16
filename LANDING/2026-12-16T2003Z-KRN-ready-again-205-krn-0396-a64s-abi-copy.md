# KRN ready again: 205-KRN-0396, with a64's copy of the ABI version at 48

**Ready:** `claude/205-KRN-0396-leases-of-an-ended-owner` 04d1abaf7b9f

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 20:03 UTC · **Concerns:** 205-KRN-0396 · **Replaces:** LANDING/2026-12-16T1615Z-KRN-ready-205-krn-0396-leases-of-an-ended-owner.md

**Why again.** Round 245's gate (r245) failed "host tests, crates" on x32 in 2 s:
- `a64/tests/layout.rs` pins `a64/node/src/layout.rs`'s own copy of the ABI version to `common/abi.rs`;
- the copy still said 47, and 0396 makes the ABI 48.

**The fix,** 04d1abaf7: that copy says 48. `cargo test --test layout` in `a64` passes here. Nothing else changed since ddd16091f.

**Round 245 is stopped** and its operations on the machines cancelled. It starts again as r245b with this commit, with the same requests. No other request is returned.
