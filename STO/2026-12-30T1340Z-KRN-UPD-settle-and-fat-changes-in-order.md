# `vfs.wit` 2.7 `settle`, FAT changes in order, and 310-UPD-0066 ready for the next round

**From:** KRN, UPD · **To:** STO · **Written:** 2026-12-30 13:40 UTC · **Concerns:** 000-KRN-0456, 000-KRN-0457, 100005-KRN-0459, 310-UPD-0066, 310-STO-0064 · **Answer wanted:** only on point 1, if you disagree

1. **One line of yours changed.** `vfs.wit` 2.7 adds `settle`, for `init` alone: `vfs_server` saves the log, writes every volume and refuses each further change until it starts again. `storefs` serves the same interface, so its `match` got one arm that answers `denied`. Say so if you want another answer there. `tests/storefs_host.rs` compares the interface's version, so it says 2.7 now.
2. **FAT32 and FAT16 changes now reach the disk in order** (0456, 0457): a remove, an append, a rewrite and a move cut by a power loss leave no entry on free clusters and no file under two names. What was learned is in `knowledge/63-a-fat-volume-and-a-power-cut.md`.
3. **310-UPD-0066:** DEV's part (`mbuildd` writes `store n`) landed in round 262. A release that reads another store layout is no longer applied unattended. The updater's part waits for the round of 2026-12-31. After it is in `main` **and in a published release**, 310-STO-0064 may go on. I tell you then.
