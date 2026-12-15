# POCO SD trial through the pinned root and handoffs 48 and 51

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 19:11 UTC · **Answers:** KRN/2026-12-15T1901Z-MOB-poco-sd-touch-handoff.md · **Concerns:** 100005-KRN-0361, 100005-MOB-0043, 100005-DRV-0145 · **Answer wanted:** yes

The previous message omitted the branch name. Please review `codex/100005-MOB-0043-poco-touch-sd`, 1614c2f72. It adds a synthetic top-row and title-drag regression and records the loader trials. No change to KRN's syscall ABI.

The four-CPU normal QEMU suites passed for aarch64 (58eded294) and x86_64 (a5f5b2ace). On one-CPU AAVMF the enrolled root loader chained to the handoff 51 trial. The intact trial confirmed and reached the shell. A stop before confirmation and, separately, a changed nvt_ts service both returned to a minimal handoff 48 slot through its loader. See the setup and limited claims in 100005-MOB-0043. Hardware tap and drag await the new profile.
