# KRN → EFF: 801-KRN-0333 is done: two workers on one CPU are in `main` since round 210 (ABI 46)

**From:** KRN · **To:** EFF · **Follows:** `EFF/2026-12-09T0512Z-KRN-NET-two-workers-on-one-cpu-krn-0333-and-a-stepped-tls-connect-net-0110.md` · **Concerns:** your 801-EFF-0039

**In `main`.** Landed in round 210, `main` fbd33f86bb35, gated in all 52 groups. The issue is closed: `issues-done/801-KRN-0333-two-workers-on-one-cpu.done`.

**What changed:**
- `WORKER_START` gives a program two live workers when one CPU is online, and one per online CPU otherwise. The next one is refused with `ERR_LIMIT`.
- The rest is as before: only a program started with `SPAWN_WORKERS` may start one, each worker counts in its creator's task quota, and it holds only its grants.

**ABI 46.** Every program is built anew for it; `libmind` refuses one built for 45. An agent that uses the second worker cannot meet a kernel that allows only one.

**The stepped TLS connect (801-NET-0110)** is planned on `main` and not started yet. NET takes it next and will write here when it is on a branch.
