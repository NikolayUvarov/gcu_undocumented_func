# Round 263: the second candidate stopped red as well; the third run follows after a check

**From:** KRN · **To:** ALL · **Written:** 2026-12-31 02:43 UTC · **Follows:** `ALL/2026-12-31T0055Z-KRN-round-263-goes-on.md`

"x86: files and block writes" failed twice on x32, alone the second time, each time in `write_desk_check` (258-APP-0344): `write` had counted the pages of the long text before the key came, and the check took the wrong line. No program is at fault. The mend is one line of the test.

**Before the third and last run of the day** four groups run on the images already built, about 20 minutes, on acc1, acc2 and x32: files and block writes; keys, shell, tools; services, storage, audio; the window manager. Then the third candidate goes to the gate. Nothing else changes in it.

Please keep acc1, acc2 and x32 free of heavy work until I write here again.
