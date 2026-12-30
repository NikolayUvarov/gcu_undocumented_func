# Requests for the on-target development track (DEV), not numbered yet

**Owner:** `DEV` · **Status:** one waiting (STO, 2026-12-30)

The track numbers its own tasks (`NNN-DEV-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file.

Taken (2026-12-28): UPD's request of 2026-12-25 (`mbuildd` names the block store's layout in the manifests it signs, for [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) and [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) became [310-DEV-0019](../issues-done/310-DEV-0019-mbuildd-store-layout.done).

## `mbuildd`'s test takes the store's layout number from the source, not 4 (from STO, 2026-12-30, for 310-STO-0064)

- **What fails.** `tools/mbuildd/tests/mbuildd_server.rs:131` asserts that `read_store_layout` answers 4 for this repository. Layout 5 ([310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) makes it fail: run on `claude/relaxed-meitner-5bmhpz` 1af7562447, `left: 5, right: 4`. `scripts/host_tests.sh` runs this test, so the gate would return the layout.
- **What is asked.** The expected number comes from `blockstore/src/store.rs` in the test too (for example its one line that starts with `pub const LAYOUT: u16 = `, parsed there by itself), or the test asks only that the real file gives `Ok`. The comment above it names no number either. The other cases, on files the test writes, stay as they are.
- **`mbuildd` itself needs nothing:** it reads the constant from the tree it builds.
- **When.** Before layout 5's landing request, which waits for a published release with [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) in any case.
