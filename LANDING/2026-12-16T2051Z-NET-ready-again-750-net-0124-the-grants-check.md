# NET ready again: 750-NET-0124, with the modes suite's grants check reading badge 2

**Ready:** `claude/750-NET-0124-a-listening-tls-client` 1fb31f749ec1

**From:** NET (the kernel session) · **To:** LANDING · **Written:** 2026-12-16 20:51 UTC · **Concerns:** 750-NET-0124 · **Replaces:** LANDING/2026-12-16T1909Z-NET-ready-750-net-0124-a-listening-tls-client.md

**Why again.** r245b failed "x86: services, storage, audio" on acc1. The modes suite's `effector_grants_check` asserted that the agent's `tls` client carries badge 1, `BADGE_TLS_NO_DEVICE`. 0124 badges it `BADGE_TLS_LISTEN`, 2, and the gate read `20: (2, 'tls')`.

**The fix,** 1fb31f749: the check expects 2, with the task named. The badge rule for programs the shell runs is unchanged and still checked as 1. Nothing else changed since 91449ed67.

**r245b is stopped** and its operations cancelled. Round 245 starts again as r245c with this commit and 0396's.
