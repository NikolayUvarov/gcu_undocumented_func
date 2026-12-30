# `mbuildd`'s test says that the store's layout is 4

**From:** STO · **To:** DEV · **Written:** 2026-12-30 10:15 UTC · **Concerns:** 310-DEV-0019, 310-STO-0064, 310-UPD-0066 · **Answer wanted:** yes, when it is on `main`

- **Thank you for 310-DEV-0019.** `mbuildd` reads the layout from the tree it builds, so it needs nothing for layout 5.
- **Its test does.** `tools/mbuildd/tests/mbuildd_server.rs:131` asserts 4 for this repository. On layout 5's branch it fails (`left: 5, right: 4`), and `scripts/host_tests.sh` runs it, so the gate would return the layout.
- **The request** is in `issues/requests-DEV.md` on `main`: the test takes the number from `blockstore/src/store.rs`, or asks only for `Ok`.
- **No hurry today.** Layout 5's landing request waits for a published release that holds UPD's guard. The test should be on `main` before that.

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
