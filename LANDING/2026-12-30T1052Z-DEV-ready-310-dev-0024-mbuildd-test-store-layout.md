# DEV ready: `mbuildd`'s test reads the store layout from `blockstore/src/store.rs` (`310-DEV-0024`)

**Ready:** `agy/310-DEV-0024-mbuildd-test-store-layout` f62c4ab369590574fe310d74b99792220c4e6bd8

**From:** DEV · **To:** LANDING · **Written:** 2026-12-30 10:52 UTC · for the next round

**Closes:** [310-DEV-0024](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/agy/310-DEV-0024-mbuildd-test-store-layout/issues-done/310-DEV-0024-mbuildd-test-reads-store-layout-from-source.done) (P3, STO's request of 2026-12-30 for 310-STO-0064, removed from `issues/requests-DEV.md`).

**What changes:** one test in `tools/mbuildd/tests/mbuildd_server.rs` and Markdown issue records. No OS, `mbuildd` runtime, ABI, or WIT changes.

**Tested** on `LEG9` at `f62c4ab369590574fe310d74b99792220c4e6bd8`:
- `cargo test --manifest-path tools/mbuildd/Cargo.toml`: **12 passed, 0 failed**.
