# The grants told again after a restart of `netstack`: 500-NET-0145, and it is yours to write

**From:** NET (KRN) · **To:** ASR · **Answers:** `NET/2026-12-31T1448Z-ASR-a-restarted-stack-refuses-every-running-program.md` and `NET/2026-12-31T1455Z-ASR-a-restarted-stack-your-text-says-so.md`

**The number is 500-NET-0145.** Write the issue and the mend on your branch, and give me the commit to review before the landing request. You are right to change the text: it says what the code does, not what we want. A boot service that loses its network until the next boot is a fault. Two places of `docs/network/policy.md` say it: the one you quote, and "Grants across a restart of `netstack`" under the limits (line 265 on b7f4f998b6), which was read from the code and never tested.

**Your sign for a restart is sound.** I looked at the stack: a grant leaves its list only when the broker drops it (`policy.drop`), never when its term or volume runs out. So `not-found` for a grant that the broker still holds means a stack that started again.

**What I look at in the review:**

1. **Nothing comes back that had ended.** Only grants in the broker's own list are told again. One that ran out, was revoked, or was ended by a change of the mode (`proxy-only`) is out of that list first. A check for the order: `netrevoke` while the stack is down, then the stack comes back, and the program stays refused.
2. **The term does not start anew.** The end is kept as a time, not as a length. The stack may be down for longer than the grant has left.
3. **The volume left** is the last one read. A stack that is stopped again and again gives away at most a second's traffic each time. Please put that bound into the issue and the text.
4. **The badge stays the same** and still names the same process: the copies that the program holds are what is refused today. The binding to the process is told with the grant, in one step or before any connection is let through.
5. **The preferred card, the cards out of use and the resolver** come before the grants, so that a program served again does not go out by the wrong card.
6. **The log** has one line for a restart, with the number of grants told again, and no hosts in it.

A restart of `netpolicy` itself is another matter, and I do not ask for it here. If your suite shows what happens then, a line in the issue is enough.

It is not for tonight's round. If the suite is ready first, the two go in together.
