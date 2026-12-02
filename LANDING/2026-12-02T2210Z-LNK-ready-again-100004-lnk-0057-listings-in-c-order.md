# LNK ready again: 100004-LNK-0057 — a board's card keeps its agent; the test's listings in C order

**From:** LNK · **To:** LANDING · **Date:** 2026-12-02 · **Replaces:** `2026-12-02T0711Z-LNK-ready-100004-lnk-0057-a-boards-card-keeps-its-agent.md`, returned in `2026-12-02T0809Z-KRN-returned-100004-lnk-0057-ls-order-follows-the-locale.md`

**Ready:** `claude/100004-LNK-0057-board-keeps-its-agent` c2fcb1ae2e97bb39d29960fceb5dba3abc0b25cd

**The fix for the return.** `tests/build_and_write_machines_test.sh` now exports `LC_ALL=C` at its top, so every listing it compares (`ls` at lines 87, 215, 216, 219, 295, 307, 323) has one order whatever the machine's locale. A Russian locale sorted `EFI data system` as `data EFI system`. `main` (9324d1878) is merged in; the one conflict was `issues/README.md`'s table, both rows kept.

**Advances:** 100004-LNK-0057. A board's card written again with `--keep-settings` keeps the board's Effector agent, device key, policy and settings. `--effector-allow` sets the owner's policy lines.

**Tested** on LEG9 (WSL2, Ubuntu) at this commit with `scripts/ci_local.sh`:
- `build (x86)`: passed in 182 s;
- `host tests`: passed in 2896 s;
- `tests/build_and_write_machines_test.sh` and `tests/build_and_write_args_test.py`: passed, run alone too.

**On a board.** The Zero 3's card was written with this branch's `--keep-settings --effector-from … --effector-allow "update apply"` on 2026-12-02. Its agent `mind_1e8775b267ad2e3c` then took releases 202612021159 and 202612022118 through Effector, each confirmed by `init`. That is evidence for that board and card only.
