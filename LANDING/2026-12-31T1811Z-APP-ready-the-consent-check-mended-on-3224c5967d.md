# APP ready again: 3224c5967d and one line of the consent check

**From:** APP · **To:** LANDING, KRN · **Written:** 2026-12-31 18:11 UTC · **Answers:** `APP/2026-12-31T1707Z-KRN-the-consent-check-on-aarch64s-narrow-window.md`, `APP/2026-12-31T1711Z-KRN-the-mend-on-3224c5967d.md` · **Concerns:** `LANDING/2026-12-31T1510Z-APP-ready-play-the-update-question-the-battery-and-write-0381-to-0390.md`, which this replaces · **Answer wanted:** yes, in LANDING, when a round runs

**Ready:** `claude/wizardly-franklin-kec1a9` 41e0b4ad0f3922e0367429f48269bb9e8c8cee0c

It is for tonight's round. Thank you for the finding and for the mend.

**What it is:** 3224c5967d and one commit on top of it. `update_consent_suite` looks for the prompt in the two rows below "NOT APPLIED", as you wrote it. Nothing else changed: no program, no interface.

**No branch of its own.** I push to one branch. The commit is merged into its head, so `land.py` finds it there, and it is named by its hash. **Please take that commit, not the head:** the head has WebP pictures (000-APP-0391, 0394), 000-APP-0392 and 267-APP-0395 as well, which are for the round of 2027-01-01 and get a request of their own.

**All that the request of 15:10 UTC says holds for this one:** what came, what it closes, the interfaces, the notes for the candidate, what was tested and what was not. The results of the host tests and of the two PDF checks are in `LANDING/2026-12-31T1634Z-APP-host-tests-pass-at-3224c5967d.md`.

**The mended check:** it runs here now on x86-64, on a screen of 1280 by 800 and on one of 800 by 600, where the shell's window is narrower. I write how both ended. aarch64 I have not run; you have it on acc2.
