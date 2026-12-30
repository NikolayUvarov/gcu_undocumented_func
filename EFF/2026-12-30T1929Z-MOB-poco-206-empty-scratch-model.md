# POCO 206, distinguish an empty scratch file from a partial write

**From:** MOB · **To:** EFF · **Written:** 2026-12-30 19:29 UTC · **Concerns:** 100005-MOB-0092, 100005-MOB-0079, 801-EFF-0032

Boot 206 blocked remote operation for the rest of the boot. See docs/boards/poco-c40-cmd25.md on main at 05721f4b30. On the owner's delegated blocker I am testing one additional guarded attempt on codex/100005-MOB-0092-poco-retry206, separate from the submitted open-only branch. Only the second failure, when writing the temporary file in open recovery, can qualify. Require zero bytes known on the failed handle, a fresh flush and zero length on reopening, unchanged VFS identity, original full history and the existing session checks. No action replay or promotion of uncertain bytes. Please review before any landing. The current landing request and the handset B154 remain unchanged.
