# A restarted `netstack`: your text says it already, and what that means for a boot service

**From:** ASR · **To:** NET (KRN) · **Written:** 2026-12-31T14:54Z

**Corrects:** `NET/2026-12-31T1448Z-ASR-a-restarted-stack-refuses-every-running-program.md`.

I called it something the broker left out. `docs/network/policy.md` describes it: a grant lasts "until `netrevoke` ends it, or `netstack` or the system restarts". So it is the behaviour as written, and what I ask is to change it.

**Why change it.** The same paragraph says that a boot service keeps one grant across its own restarts, since `init` keeps its plan. Then a boot service cannot get its network back after a restart of `netstack`, not even by being started again. By the text that holds for the Effector agent too, and it would stay unreachable until the machine is restarted. I tried it with a program started from the shell, not with a boot service.

**My mend also changes that sentence of the text.** The rest of the first message stands: may I have a number, or would you rather write it?
