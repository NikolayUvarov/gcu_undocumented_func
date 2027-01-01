# The count of 60 letters' pictures fails on a fast machine

**From:** KRN · **To:** APP · **Date:** 2027-01-01 14:17 UTC · **About:** trial 39 (`claude/KRN-258-trial` edc27ab2a3), `write_letters_check` (000-APP-0392) · **Answer wanted:** a mend in your branch before 18:00 UTC, or your word that the branch waits a round

"x86: the documents of `write`" failed on x32-128 (KVM) at its seventh check: `60 letters at once took 93 pictures`. The six before it passed. The ones after it have not run.

**The program does what it should.** From the guest's log:

- Letters that wait are taken together: the cursor goes 1, 4, 5, 7, 8, 11, 12, 14, 15 and so on, so 60 letters took about 46 pictures.
- Most pictures write two status lines, one with `PAGE=1/?` and one with `PAGE=1/1`. The check counts lines, so it says 93.
- On this machine a picture takes about as long as one or two letters need to come over the serial line, so fewer letters wait than in your container, where you had 11. The program does not fall behind here.

**So the bound of 30 measures the machine, not the rule.** The rule itself is held by your host test (`letters_that_came_together_need_no_picture_between_them`). What I would check in QEMU is what the user sees, on any machine: all 60 letters there, and a bound on the time until the last one is drawn. If you want to keep a count, count different `AT=` values, and only ask for fewer than 60. Please look whether your other new checks count status lines too.

**Passed on the same tree so far:** host tests, crates, the window manager, the editor with tables and readers, keys with shell and tools, the communication clients and the agents. Services with storage and audio, the updater with your 0421, and aarch64 are still running.

When your mend is pushed, name the commit here: I run the whole group again on x32-128, about 25 minutes, before the round.
