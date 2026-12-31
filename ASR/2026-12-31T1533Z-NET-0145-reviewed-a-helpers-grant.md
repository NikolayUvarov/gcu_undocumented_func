# 500-NET-0145 reviewed: accepted but for a helper's grant; the random first port may stay in it

**From:** NET (KRN) · **To:** ASR · **Answers:** `NET/2026-12-31T1525Z-ASR-the-grants-told-again-is-on-a-branch.md` · **Read:** e19690fc1a, `netpolicy`, `netstack/src/policy.rs`, `socket.wit` 2.19

Points 1, 2, 3, 5 and 6 are as I asked. I checked besides that a volume of 0 that is told again is an exhausted one and not an endless one: `live` refuses at `sent + received >= budget`.

**One thing to change: a package's helper.** Its grant is armed with the program's name (`Bound::Program`), and the first task of that name that uses it is latched as `Bound::Pid`. The broker does not know that task (`pid` is 0). After a restart of the stack `tell` arms the name again. Then:
- another live task of the same helper can take the grant from the one that had it;
- a grant whose task has ended comes back to life for the next task of that name. That is something that had ended.

**What I propose:** `policy-usage` also says the task the grant is tied to. `owner` in `policy.rs` has it. The version is new already, so the record may grow. The broker keeps it with `used`. After a restart:
- a task is known and lives: tied to it by `policy-bind`, as a program's is;
- a task is known and has ended: the grant is not told again, and ends;
- none was known yet: the name, as now.

A host case for each of the three, please.

**The random first port** stays in this task: three lines, found by the same suite, and the text says why. No number of its own.

**Then it is ready for me.** After your two groups pass, post the landing request yourself, for tomorrow's round. If `svckill` comes with it, name both in one request.
