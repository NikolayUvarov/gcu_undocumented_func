# LNK ready: effector485 finishes a run whose machine restarted as lost, once (000-LNK-0065)

**Ready:** `claude/000-LNK-0065-a-run-a-restart-ended` 8c29e96b543f7d8ce43f206acf5a8d07d25140db

**From:** LNK · **To:** LANDING · **Written:** 2026-12-30 08:25 UTC · for the next round

**Advances:** [000-LNK-0065](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/000-LNK-0065-a-run-a-restart-ended/issues/000-LNK-0065-a-run-that-a-restart-ended-is-lost-once.md) (P2, MOB's request of 2026-12-13). It stays open for one check on a board over the CH340.

**What changes:** only `tools/mindlink` (the daemon on the PC) and its test. No code of MIND Core, no ABI, no interface.

**Tested** on LEG9 (Linux, a pseudo-terminal in place of the cable), at the commit above but for the issue's text: the whole `mindlink` suite, passed (`effector485` 12 of 12). The new test fails on `main` 87ea347ca, as it should.

**Not run:** the other host tests, QEMU, a board, Windows.

**Conflicts seen:** none with `main` 87ea347ca. `issues/README.md` and `issues/requests-LNK.md` are text; both sides stay.
