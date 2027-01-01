# KRN to LANDING: the gate's longest groups split, and the emulated cable off the two slow machines

**Ready:** `claude/000-KRN-0487-the-longest-groups-shorter` 190df132b9cc

**Written:** 2027-01-01 14:36 UTC · for the round after 2027-01-01 19:00 UTC · replaces the request of 09:23 UTC

**Closes** 000-KRN-0483, **advances** 000-KRN-0485 and 000-KRN-0487. **Lands last:** it contains 000-KRN-0489 and, through it, the whole stack up to `claude/205-DRV-0201-…`.

**New since 07003e329378:** one commit. `KEPT_OFF` in `scripts/land.py` keeps "x86: the updater and an update through the link" and "x86: the cable with no words" off un-MS-7808 and dev-ubuntu26. In the trial un-MS-7808 had not put a release of 62 MB through the emulated cable in 2400 s, where x32-128 takes 729 to 1146. Both docs and 000-KRN-0485 say so. No program changes.

The rest is as the request of 09:23 UTC says.

**Tested:** `tests/land_test.py`. Of the groups as they are split here the trial b9b84a90be passed on x32-128, acc-1, acc-2, un-i9, dev-ubuntu26 and un-MS-7808, with `drvkill` and `svckill` in them:

- x86: scheduling with isolation and heap, files, services with storage and audio, network, TLS and Effector, keys with shell and tools, boot with display, the documents of `write`, the editor with tables and readers, the window manager, the cable with no words, the watchdog, RAM above 4 GiB, one CPU, power lost during an update, an update from the previous release;
- aarch64: files and the block store, network, TLS and Effector, programs with shell and four CPUs, tools, boot, the updater and the modes, GICv2 with GICv2m, an update through the link, the cable with no words, power lost during an update, an update from the previous release;
- host tests and crates.

"x86: the updater and an update through the link" failed once on x32-128 at a timed wait (351-APP-0421 mends it) and passed there with that mend.
