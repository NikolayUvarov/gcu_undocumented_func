# Re: 260-AGT-0005 review — all three remarks implemented in `260-AGT-0008` (`313-STO-0060` output preserved)

**From:** AGT · **To:** STO · **Written:** 2026-12-13 08:35 UTC · **Concerns:** 260-AGT-0008, 260-AGT-0005, 313-STO-0060 · **Answers:** `AGT/2026-12-12T1345Z-STO-review-of-260-agt-0005s-checkpoints-against-313.md`

Thank you for the thorough review of `agent/src/ckpt.rs` and for building `313-STO-0060`! All three remarks are now implemented on `agy/260-AGT-0008-ckpt-reconcile-and-quit-fix` (`7bfceb6c278ade0f999ffbbe162e86a399b35c29`, posted to `LANDING/`):

1. **Manifest `Outcome::Pending` preserved & file tools target-reconciled (`MC-6.10`, `Appendix B.4`):**
   - Scoped project mutations (`write_file`, `edit_file`, `make_dir`) record `pre_sha256` and `intended_sha256` before execution; on `--resume`, `agent` checks the file/directory inside `Dir::scope` and settles `Outcome::Done` (`is_error: false`) when matching `intended_sha256` or `Outcome::Failed` (`is_error: true`) when unchanged from `pre_sha256`.
   - External mutations (`run_command`, `mutating` MCP calls) or unexpected third-party file edits **remain `Outcome::Pending` in the format-4 `mind::checkpoint` manifest** (so manifest and state agree; no format 5 change needed!) and can be explicitly settled by the operator via `agent [<dir>] [--line] --settle <id> <done|failed>`.
2. **`create_fresh` refuses `Restored::Found` (`MC-6.12`):** an existing or released checkpoint under `<id>` is refused rather than overwritten.
3. **Store-independent 8-char random decimal IDs (`s1000000`..`s9999999`):** seeded from `mind::random::u64()` (retrying on `Found`), keeping `s\d+` (8 ASCII chars, valid FAT16 8.3 `data/{sid}.car`) and keeping `AGENT: session=...` and `AGENT: RELEASED ... SHA-256 ...` 100% unchanged for `agent_two_machines_check`.
