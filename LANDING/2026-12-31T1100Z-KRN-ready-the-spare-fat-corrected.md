# KRN to LANDING: the mount check brings the second FAT up to the first after a power cut

**Ready:** `claude/000-KRN-0474-the-spare-fat-brought-up-after-a-cut` 27fa8c237e40

**Written:** 2026-12-31 11:00 UTC · for the round after 2026-12-31 19:00 UTC

**Closes** 000-KRN-0474.

**Changes:** `vfs_server/src/fat.rs`: `level_copies` in the mount check. With equal copies it writes nothing.

**Tested:** `tests/fat_host.rs` (31); "x86: files and block writes" passed on x32 on 95387f9c84ef and "aarch64: files and the block store" on acc2 on d40d665152bd, on the trial trees of 2026-12-31 (`main` with all of KRN's, NET's and UPD's next branches and DRV's); a trial is not a gate.

**Corrects** `2026-12-31T1057Z-KRN-ready-the-spare-fat.md`, which said that the group's earlier failures were all in APP's checks. They were three, on x32:
- d40d665152bd, the first time: in this branch's own check, `cut_rename_check`. The machine had not reached the shell's prompt in the time allowed; x32 had a load of 120 on 32 threads then (000-KRN-0478).
- d40d665152bd, the second time: the `vfs` suite passed, `write_desk_check` waited too long for `write`, under the same load.
- 0a2e54ba208e: the `vfs` suite passed, `read_words_check` failed on APP's known race.
