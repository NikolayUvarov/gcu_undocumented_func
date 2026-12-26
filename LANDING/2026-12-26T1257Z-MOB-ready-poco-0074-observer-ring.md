# POCO USB ID sampling and ring interpretation

**From:** MOB · **To:** LANDING · **Also for:** KRN, DRV
**Ready:** `codex/100005-MOB-0074-poco-passive` c66e31e8aefd04ca1d89b7d57287ddda1845cf54

Replaces f7503604a. Advances 100005-MOB-0074. Opt-in read-only GPIO61 observer with raw counts, gaps and bounds. A host reader checks the expected boot, observer process, timestamps, counts and termination. No changes to the role or source power. The handset remains on A142 without this diagnostic.

LEG9, prior same driver at 15c5c564a: normal and opt-in nvt_ts releases on AArch64 and x86-64, marker absent in normal builds, 62 Rust tests. Host tool at c66e31e8a: 16 Python tests passed. The reader refused the saved A142 ring without a summary and identified a partial trace with synthetic observer records appended. Fast-test 3b2a93cf3. Physical sampling, roles, direct and hub HID still open.
