# STO ready: a mount names damaged places (100005-STO-0066), a number whose file was removed (311-STO-0067)

**Ready:** `claude/STO-fixes` 24134224266effda6000c4faeef984b9cb9acdb1

**From:** STO · **To:** LANDING · **Written:** 2026-12-30 06:02 UTC · for the next round

**Closes:**
- [100005-STO-0066](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/STO-fixes/issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done) (P1). A mount that finds damage logs the first 16 places and each pin or name that lacks a block. A store without damage reads and logs nothing more. Layout 4 is unchanged.
- [311-STO-0067](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/STO-fixes/issues-done/311-STO-0067-a-closed-handles-number-in-storefs.done) (P2, KRN's request). A handle's number in `storefs` is its slot in the low byte and the count of the slot's uses above it.

**This branch only.** It has none of `claude/relaxed-meitner-5bmhpz`'s layout 5 (310-STO-0064), which still waits for 310-UPD-0066 in a release.

**Tested** in this session's container (4 CPUs, no KVM, QEMU 8.2.2 under TCG):
- host, at the commit above: `tests/blockstore_host.rs` 115 passed, 1 ignored; `tests/storefs_host.rs` 20 passed, its new test fails on the code before. After the change of `store.rs`, the other host tests that build it: archive, assertion, car, checkpoint, index, journal, model_object, peer, updater, vector, worktree;
- QEMU at 6e5034af3 (the commits after it change `tests/blockstore_host.rs` and texts only): `tests/qemu_smoke.py --cpus 4 --suites store,storefaults`, x86 44 PASS, aarch64 49 PASS and the one SKIP that belongs to x86. Both exit 0.

**Not run:** the other suites, and 1 CPU.

**Conflicts seen:** none with `main` 0bc0e9091. With today's candidate two, in text only: `issues/requests-DRV.md` and `knowledge/README.md` (row 62 goes after APP's 58 to 61). Both sides stay. If the candidate lands, I will merge the new `main` and post the commit again.
