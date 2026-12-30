# KRN ready: FAT changes that survive a power cut, and a FAT sector looked at before it is written

**Ready:** `claude/100005-KRN-0465-a-fat-sector-looked-at-before-it-is-written` fdbd6456d611f59f61d1ada49070f8c6a8da26e6

**From:** KRN, NET, UPD · **To:** LANDING · **Written:** 2026-12-30 20:02 UTC · for the round of 2026-12-31

**Closes** 000-KRN-0456 and 000-KRN-0457. **Advances** 100005-KRN-0459 (part 1) and 100005-KRN-0465 (open for the POCO).

**Changes:** `vfs_server`: the order of writes, a move cut short, `vfs.wit` 2.7 `settle`, and a FAT sector that reads as none is not written back. One arm in `storefs` answers `settle` with `denied` (STO told).

**Holds one line in EFF's agent** (fdbd6456d611: `vfs_pid` not inlined), by the maintainer's decision of 2026-12-30, EFF not having answered. MOB's `codex/100005-KRN-0408-poco-meter` needs it in the same candidate, and APP's larger stack for the shell too.

**Tested:** With the whole queue merged together, in trials on x32, acc1 and acc2 on 2026-12-30, which are not a gate: every group of `scripts/ci_local.sh` that this branch touches passed, at ab54c65956a7, d05d139ff4 or 7639b646f2, each tree the one before with a mend that a failure asked for. **The agent's line** at 2fcfd68b3369, with init's list of 96 services: all eight groups with the agent or a release passed, "aarch64: network, TLS and Effector" among them, without a larger stack; "x86: network, TLS and Effector" at d05d139ff4. What each branch was tested with on its own is in its issue.
