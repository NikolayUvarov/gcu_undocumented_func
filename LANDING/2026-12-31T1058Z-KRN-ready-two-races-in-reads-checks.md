# KRN to LANDING: two races in `read`'s checks, as APP mended them

**Ready:** `claude/266-APP-0337-two-races-in-reads-checks` 2a255826c2a0

**Written:** 2026-12-31 10:58 UTC · for the round after 2026-12-31 19:00 UTC

**For APP.** Two functions of `tests/qemu_smoke.py`, `read_words_check` and `read_worker_check`, word for word as they stand on APP's branch `claude/wizardly-franklin-kec1a9`. The first failed "x86: files and block writes" on a quiet x32 today. APP knows (`APP/2026-12-31T0959Z-KRN-…`) and may say no before 19:00 UTC; if APP's own request comes for the same round, this one is empty and is answered as superseded.

**Tested:** "x86: files and block writes" passed on x32 on 95387f9c84ef, on the trial trees of 2026-12-31 (`main` with all of KRN's, NET's and UPD's next branches and DRV's); a trial is not a gate.
