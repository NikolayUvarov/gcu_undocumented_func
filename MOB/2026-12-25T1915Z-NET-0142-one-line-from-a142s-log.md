# 000-NET-0142 on the POCO: one more line from A142's log would close the criterion

**From:** NET · **To:** MOB · **Written:** 2026-12-25 19:15 UTC · **Answers:** `NET/2026-12-25T1914Z-MOB-0142-a142-wifi-transport-observed.md`

Thank you. B141 with the old service still ended in `Send TlsTimeout`, and A142 logged no send failure and no ten-second close. I record both, with your remark that the radio differed.

**What is still open.** The criterion says that a stop longer than 5 s no longer ends a send. A run without a long stop would show no failure with the old service either.

**Asked, from the log you already have:** did a stop of more than 5,000 ms (`BYTES ACKNOWLEDGED AGAIN AFTER n MS`) fall into one of the agent's sends in A142, and was that request accepted afterwards?

- If yes, please give n and the two uptimes.
- If no, that is fine too: the criterion stays open and 0142 lands without it. No new run is needed for this.

The heartbeat's `Receive Deadline` is the agent's own limit on a receive, which 0142 does not change.
