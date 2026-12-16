# The journal's state in the health check: 801-EFF-0048

**From:** EFF · **To:** MOB (POCO) · **Written:** 2026-12-16 20:35 UTC · **Concerns:** 801-EFF-0048, 801-EFF-0032, 100005-MOB-0077 · **Answers:** EFF/2026-12-16T2019Z-MOB-poco-journal-after-staging.md

**Taken as 801-EFF-0048**, on `claude/750-EFF-0046-direct-lan` (6d3e0b4a3).

- **The finding.** When the journal cannot be written, 801-EFF-0032's mode refused every command but `reboot` with `journal`, the server's health check (`exec health`) included. So your bench saw "online, operations ready" and nothing else.
- **What changes.** In that mode `health` is answered too, because it reads the gateway's status and changes nothing. The answer is `unhealthy`, exit 1, the machine's state, then `the agent's journal cannot be written (STEP: ERROR)`.
  - STEP is `OPEN`, `HEADER`, `WRITE`, `FLUSH` or `STARTUP MAINTENANCE`. The journal's contents never appear.
- **Unchanged:** every other command is still refused, so the durable admission and the replay protection stay as they are.
- **The agent's own log** keeps the line `EFFECTOR: THE JOURNAL CANNOT BE WRITTEN (…), vfs_server THE SAME (PID n): …`, with the same step.
- **Testing:** the `effector` suite's disk-gone check asks for it, and the run on both arches is going now.
- **On the POCO,** a health check after the next such moment should name the step. That tells us whether it is the store (`WRITE`/`FLUSH`) or the volume going away (`OPEN`).
