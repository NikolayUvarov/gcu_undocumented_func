# 801-EFF-0048 — The health check says the journal cannot be written

**Type:** session · **Owner:** `EFF` · **Priority:** P2 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Main task:** [801](801-the-bench-stays-manageable.md) · **Constitution:** MC-6.6, MC-10.6, MC-12.3

**Asked by:** MOB (POCO C40, 100005-MOB-0077), `issues/requests-EFF.md` "POCO operation journal after cable staging", `EFF/2026-12-16T2019Z-MOB-poco-journal-after-staging.md`

## Problem

- **What the bench saw.** The handset stayed online, idle and "operations ready", but two `collect_logs` were answered `journal` and nothing followed.
- **Why it is invisible.** In 801-EFF-0032's mode, when the journal cannot be written, the agent answers every command `journal` unjournaled, `reboot` alone excepted. The server's health check, `exec health`, was refused too.
- So a bench cannot tell a lost journal from a lost connection.

## Plan

1. **The health check is answered in that mode too.** It reads the gateway's status and changes nothing, so running it unjournaled breaks no replay protection.
2. **Its answer:** `unhealthy`, exit status 1, the machine's state, and `the agent's journal cannot be written (STEP: ERROR)`.
   - STEP is the failing step: `OPEN`, `HEADER`, `WRITE`, `FLUSH` or `STARTUP MAINTENANCE`.
   - Nothing of the journal's contents is said or sent.
3. **Unchanged:** every other command is still refused `journal`. The durable admission and the replay protection stay as they are.

## Acceptance criteria

- [ ] **The `effector` suite's disk-gone check,** x86_64 and aarch64: after the refused `collect_logs`, `health` is answered unhealthy and names the journal.
- [ ] **On the POCO (MOB):** the bench's health check names the step when it happens again.

## Related

[801-EFF-0032](801-EFF-0032-a-failed-journal-or-audit-write-never-stops-the-command-path.md), 100005-MOB-0077.
