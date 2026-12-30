# LNK ready: effector485 keeps a busy machine and ends a restarted machine's run once (000-LNK-0065, 000-LNK-0066)

**Ready:** `claude/000-LNK-0066-a-busy-shell-is-not-a-lost-machine` bf4dd4f10d37b24328d78c87984a63eed135a1f8

**From:** LNK · **To:** LANDING · **Written:** 2026-12-30 09:36 UTC · for the next round

**Replaces** `LANDING/2026-12-30T0825Z-LNK-ready-a-run-that-a-restart-ended.md` (8c29e96b5): this branch contains it, so please leave that one out. Its text said that `link` numbers its runs from 1 at every boot. It does not; the issue is corrected here.

**Closes:** 000-LNK-0065 and 000-LNK-0066 (both P2, MOB's requests of 2026-12-13 and 2026-12-12).

**What changes:** only `tools/mindlink` (the daemon on the PC), its test and `docs/link/effector485.md` in both languages. No code of MIND Core, no ABI, no interface.

- A run whose machine restarted ends as `lost`, once; the STOP that repeated is gone.
- A machine whose shell runs a long line stays `online` and is shown `busy`, not `offline`.

**Tested:**

- LEG9 (Linux, a pseudo-terminal in place of the cable): `effector485` 13 of 13, with this commit's code and test.
- The MacBook Pro over the CH340 at 460800 baud, the daemon on Windows (built at ea07414d0; since then only a comment of the test and text changed): both restart cases ended as `lost`, and the next program ran. A 35 s `ping` left the machine `online` and `busy`, and the queued operation ran right after it.

**Not run:** the other host tests, QEMU, a board of MOB's.

**Conflicts seen:** none with `main` fd3d628d5. `issues/README.md` and `issues/requests-LNK.md` are text; both sides stay.

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
