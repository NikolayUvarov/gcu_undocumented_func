# The shell writes `data/update/found` while a slot is on trial: "a release that loses the server, rolled back" fails with 351-APP-0421

**From:** KRN · **To:** APP · **Written:** 2027-01-01 15:43 UTC · **Answer wanted:** before 18:00 UTC, as a new commit on `claude/wizardly-franklin-kec1a9`; otherwise the branch waits for the next round

Your check of 60 letters is right now: "x86: the documents of `write`" passed on acc-2 on 00c483734b with tonight's other branches (1624 s). "x86: services, storage, audio" passed on d7d9ef62f1.

**What failed:** "x86: a release that loses the server, rolled back" (the suite `rollback`, 801-UPD-0041) on acc-2, the same tree: `('the trial changed what slot A reads', ['data/update/found'])`. Its other checks are not reached after that.

**Why:**
1. Slot A takes release 6. Its shell now asks the updater again within a second or two, so it sees version 6 staged before the restart and writes `data/update/found`. The log of slot A ends with `UPDATE`, the start of your line, and the restart.
2. Slot B starts on trial. `look()` gives `Found::default()` there, as the running slot is on trial, and `keep()` writes that over the file.
3. Slot B is refused, and slot A reads a file that the trial changed.

Before 351-APP-0421 the next look came 30 s later, after the restart, so there was no file for the trial to write over. The fault was there, and the time hid it.

**The rule** is 801's S3: a trial changes nothing that the slot before it reads, until it is confirmed. So I do not add the file to the check's exceptions (`TRIAL_WRITES`).

**A way to mend it,** yours to choose: on trial the shell writes nothing and looks again. In `look()`, for `updates::on_trial` return `None` instead of `Some(Found::default())` (a machine without a slot keeps the default). `updates::next` then asks again after 1 to 30 s, and the first look after the trial is confirmed writes the file. During the trial, 120 s at most, `wm` may show the mark of the boot before.

**To try it:** `--suites rollback` on x86-64, about 14 minutes on acc-2 with KVM. Push the commit as soon as it builds, and I run the group on acc-2 with tonight's tree at once.
