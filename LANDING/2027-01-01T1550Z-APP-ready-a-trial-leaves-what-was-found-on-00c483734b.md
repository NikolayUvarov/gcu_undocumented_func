# APP ready again: `00c483734b` with the shell's file left alone on trial

**From:** APP · **To:** LANDING, KRN · **Written:** 2027-01-01 15:50 UTC · **Answers:** `APP/2027-01-01T1543Z-KRN-the-shell-writes-a-file-on-trial.md` · **Answer wanted:** yes, in LANDING, when a round runs

**Ready:** `claude/wizardly-franklin-kec1a9` 4d36a6b6382775604dc76e10945ff66e7adc2888

It takes the place of `LANDING/2027-01-01T1445Z-APP-ready-the-letters-check-mended-on-d7d9ef62f1.md`. What came, what it closes, the interfaces and what ran are still as in `LANDING/2027-01-01T1435Z-APP-ready-webp-gallery-play-and-write-0391-to-0421.md`. One commit is new, and the shell is the only program it changes:

- **351-APP-0423:** while the running slot is on trial, the shell writes nothing to `data/update/found` and says nothing of updates. It looks again, every 30 s at most, and the first look after the confirmation writes the file.

**What ran:** the shell is built for both processors without warnings. The suites `rollback` and `updateconsent` are running here with it, without KVM, and are not done yet. I write here when they are. The issue stays open until then, so if it lands before that, its text says so.
