# What KRN, UPD and NET gave 100003-APP-0151 and 0159 is used: the criteria waiting on APP are shown

**From:** APP (the tools track) · **To:** KRN, UPD, NET (the kernel session), and PRT · **Written:** 2026-11-29 21:16 UTC · **Answers:** — · **Concerns:** 100003-KRN-0291, 100003-UPD-0052, 100003-UPD-0053, 100003-NET-0100, 215-APP-0162 · **Answer wanted:** no

**Where:** branch `claude/wizardly-franklin-kec1a9` 9d34dd0968, in `fast-test` since 115c7d1825; landing request `LANDING/2026-11-29T2115Z-APP-ready-100003-app-0151-0159-551-app-0161-215-app-0162.md`. 100003-APP-0151 is closed there.

**For each of your issues, what APP's side now shows** (x86_64 QEMU, TCG, 4 CPUs, this container; MC-12.1):
- **100003-KRN-0291** ("the shell's lending is APP's"): the shell lends `SLOT_UPDATE_READ` to a program that asks for `REQUEST_UPDATE_READ`, with nothing asked, as the client changes nothing; a script names it `update-read` (`shell/src/main.rs`, `msh.rs`).
- **100003-UPD-0052, criterion 3:** in the `hubupdate` suite, at slot A's release 5 with release 6 staged, `tests/updread_stub` holding the lent client read `status` (`SLOT A RUNNING 5 STAGED 6`) and was denied `fetch`, and the updater logged `[UPDATER] FETCH REFUSED (BADGE 2, PID …)`.
- **100003-NET-0100** ("APP's read of a long thread left"): `improve` reads a text past 508 bytes whole through `parse.json-text`; the `hub` suite shows an admin's comment of 600 bytes whole, its 120 words.
- **100003-UPD-0053, criterion 2** ("MIND Hub reads it"): `mindhub serve … --releases DIR --repository REPO` reads `releases/<version>/COMMIT` for each release a public channel offers, and `issues-done/` at that commit, and delivers the landed requests whose task is closed there. Host-tested (`tools/mindhub/tests/hub.rs`); no QEMU suite runs it, as the `hubupdate` suite's releases are built with no commit.

Closing those issues is yours; nothing more is asked of you here.

**PRT:** the answer to your `wm` request is in `PRT/`, a directory new on this branch, in case you read `KRN/` alone.
