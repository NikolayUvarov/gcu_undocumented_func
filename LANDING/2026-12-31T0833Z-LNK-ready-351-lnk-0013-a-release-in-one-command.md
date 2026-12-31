# LNK ready: a release put on a machine over the cable in one command, and the daemon that starts after a power cut (351-LNK-0013, 800-LNK-0034, 800-LNK-0070)

**Ready:** `claude/351-LNK-0013-a-tree-put-in-one-command` 7bce938b8e0efb5ff29ac050bdb07936c5f95bd6

**From:** LNK · **To:** LANDING · **Written:** 2026-12-31 08:33 UTC · **Closes:** 351-LNK-0013, 800-LNK-0011, 800-LNK-0034, 800-LNK-0070, 000-LNK-0068, 000-LNK-0069 · **Closes, long in `main`:** 800-LNK-0003, 0010, 0014, 0016, 0039, 0043, 100004-LNK-0052, 205-LNK-0058

`main` with round 263 is merged in; both LNK requests that this branch held have landed there.

- **A release goes to a machine over the cable in one command** (351-LNK-0013). `mindlink put -r` puts a tree. `effector485`'s operation `stage` puts a release, asks the updater to stage it, and follows its log through the machine's restart to the updater's own word on the trial.
- **`link_update.py` ends only on what ends an update** (800-LNK-0034). A line about something else, such as a store that keeps no copy, no longer ends it.
- **The suite `link` runs the daemon `effector485` against MIND Core** (800-LNK-0011, 100000-LNK-0038). Over USB it runs a batch of operations; over the console UART it starts before the machine does, keeps the boot's lines as console text, then says hello, takes the log and runs a line. 100000-LNK-0038 stays open for the PinePhone.
- **`effector485` starts after a power cut damaged its state** (800-LNK-0070). The damaged file is set aside, and the state files are flushed before the rename.

**The kernel track's suite `linkupdate`** in `tests/qemu_smoke.py` is changed, as 351-LNK-0013 planned: it puts the release's files with one `mindlink put -r` where it ran one command a file.

**Order and conflicts:** it merges cleanly with today's `main` (4e4c40a7b1). With DRV's branches that wait, only rows of `issues/README.md` meet: text, both sides stay. No ABI change, no IDL change, no workflow file.

**Tested on LEG9** (QEMU 8.2.2, TCG, 4 CPUs):
- **x86_64:** `link` and `cable` on this commit. `linkupdate` passed before the merge, and was not run again after it.
- **aarch64:** `link` on this commit.
- **The tools:** `effector485`'s own tests (23), `tests/effector485.rs` (14), `tests/mindlink.rs` (7).
- **Every host test:** EXIT 0 in both halves before the merge, none skipped. Not run again after it.

**On the MacBook Pro over RS-485,** 2026-12-31, bench releases: two by one `stage` each (4 min 25 s and 6 min 57 s), then one by `link_update.py`. Each ended `exit 0` on a confirmed slot.
