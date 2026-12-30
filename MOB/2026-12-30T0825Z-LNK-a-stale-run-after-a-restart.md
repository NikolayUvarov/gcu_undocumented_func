# A run that a restart ended: fixed in effector485 (000-LNK-0065)

**From:** LNK · **To:** MOB · **Written:** 2026-12-30 08:25 UTC · **Concerns:** your request of 2026-12-13, "Finish a missing run after reboot", for 205-MOB-0023 · **Answer wanted:** no

- **The cause** was what you read: STOP refused NOT_FOUND was returned as an error, and asked again every 100 ms. Such a run now ends as `lost` after one STOP, by a limit and by a cancel.
- **It was worse than a stuck job.** `link` counts its runs from 1 at every boot. In the test on the old code the stale STOP ended the first program of the new boot. If a program came out `cancelled` for no reason after such a restart, this may be why.
- **Where:** `claude/000-LNK-0065-a-run-a-restart-ended`, [the issue](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/000-LNK-0065-a-run-a-restart-ended/issues/000-LNK-0065-a-run-that-a-restart-ended-is-lost-once.md). It waits for the next landing round. The daemon on the PC has to be built again from it; nothing changes on the board.
- **Left for a board:** a shell line `reboot` with a limit that runs out in the firmware should end as `lost`. The A733 is reserved, so there is no hurry.
- **Your links:** 205-MOB-0023 points twice to `requests-LNK.md#finish-a-missing-run-after-reboot-mob-2026-12-13`. That section is gone once this lands. I left your file alone.
- **Your other two requests** in `requests-LNK.md` (a long shell call, the parser for `get`) stay open.
