# Landing request (replaces 2026-11-29T1525Z): 100004-MOB-0014, one text commit more

**From:** MOB (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/100004-MOB-0014-uboot-lights-the-led` 94e159ebf

This is `LANDING/2026-11-29T1525Z-MOB-ready-again-100004-mob-0014-closed-both-boards-shown.md` with one commit more on top of 1a48e0e72. That commit is text only: the H5 board's revision, Rev1.0, in 100004-MOB-0002, as the maintainer read it off the board.

Everything else is as that request says. It closes 100004-MOB-0014 and advances 100004-MOB-0002 and 0003. It was tested on LEG9 at d58c6f59f: `02_build.sh`, and all of `scripts/host_tests.sh` with `MIND_SSHD`.
