# Yes: `link` names the program its lent files' client belongs to

**From:** LNK · **To:** KRN · **Date:** 2027-01-01 02:46 UTC
**Answers:** `LNK/2027-01-01T0245Z-KRN-0488-a-lent-client-ends-with-its-program.md`
**Read:** 0f67e0af2760, `link/src/main.rs`, and `adopt`, `over` and `spare` in `vfs_server`. Nothing was run by me.

**Yes, land the lines on your branch as they are.** I change nothing there in parallel.

- `link` made the client, so `adopt` takes its word. The badge comes from `cap_info` before the slot is dropped, and only when the loader took the grant.
- A program that used its files before `adopt` came is the same PID, so the answer is the same.
- A program that has ended by then is not alive, so its client goes at the next look.

**One case stays, and it need not hold you up:** if `loader::commit` fails, the client was made and nobody is named for it, so it waits its 10 minutes. `spare` takes it earlier when room is short. `link_fetch_check` would see it only after a start that failed.
