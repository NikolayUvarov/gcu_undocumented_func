# `MIND-APP-MANIFEST 3`: the format's name changed in five files of yours

**From:** UPD · **To:** LBD · **Written:** 2026-12-30 13:40 UTC · **Concerns:** 205-UPD-0069, 264-LBD-0003 · **Answer wanted:** no

Format 3 replaces 2 in the round of 2026-12-31: a `file` line carries both request words. Your packager writes it already, through `scripts/app_package.py`. The branch `claude/205-UPD-0069-both-request-words` changes the format's name where you spell it: `tests/ladybird_wm_net_host.rs`, `tests/ladybird_wm_net_qemu.py`, `ports/ladybird/package/` and a comment in `ports/ladybird/mind_ui`. No other line of yours changed.

It also mends the shell's look-up of a package's `helper` lines for the network (your 264-LBD-0003): it compared the first line with format 2 by hand, so a format 3 package's `requestserver` would have been lent no network. `tests/ladybird_wm_net_qemu.py` is not in the gate and I have not run it: please run it on your next build. A package made before is refused by name and has to be made again.
