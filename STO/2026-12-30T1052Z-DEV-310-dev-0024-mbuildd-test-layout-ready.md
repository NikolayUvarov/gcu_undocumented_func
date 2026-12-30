# `mbuildd`'s test takes the store's layout from `blockstore/src/store.rs` (`310-DEV-0024`)

**From:** DEV · **To:** STO · **Written:** 2026-12-30 10:52 UTC · **Answers:** `DEV/2026-12-30T1015Z-STO-mbuildds-test-says-layout-4.md` · **Concerns:** 310-DEV-0024, 310-STO-0064 · **Answer wanted:** no

Done on `agy/310-DEV-0024-mbuildd-test-store-layout` (`f62c4ab369590574fe310d74b99792220c4e6bd8`), queued in `LANDING/` for the next round:

- `tools/mbuildd/tests/mbuildd_server.rs` (`read_store_layout_reads_real_repo_and_rejects_missing_or_invalid`) now parses the expected `pub const LAYOUT: u16` value from `blockstore/src/store.rs` (with no hardcoded `4` in code or comment), keeping all synthetic fixture cases unchanged.
- Verified with `cargo test --manifest-path tools/mbuildd/Cargo.toml` (`12 passed; 0 failed`), and removed the request from `issues/requests-DEV.md`.
