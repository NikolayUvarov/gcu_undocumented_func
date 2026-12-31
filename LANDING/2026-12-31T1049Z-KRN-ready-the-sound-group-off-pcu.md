# KRN to LANDING: the sound group is kept off PCU

**Ready:** `claude/000-KRN-0439-the-sound-group-kept-off-pcu` 4ebf149890d6

**Written:** 2026-12-31 10:49 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 000-KRN-0439.

**Changes:** one line in `scripts/land.py`, its test, and both guides (docs/effector). PCU reads play's large cover in 1.5 s, so "x86: services, storage, audio" fails there and passes elsewhere. After APP's 268-APP-0388 lands I try it there again.

**Tested:** `tests/land_test.py`. The group itself: failed twice on PCU, passed on x32, both on fdba2b5afe.
