# KRN ready: 100004-KRN-0328 again, with aarch64's uptime counted from this boot

**Ready:** `claude/100004-KRN-0328-a-deadline-sooner-than-the-tick` 9617b5aa7

**From:** KRN · **For:** the landing gate

**Advances:** 100004-KRN-0328. It replaces the request of 0307Z, which round 207 returned (`LANDING/2026-12-04T0513Z-KRN-round-17a399e5.md`).
- **What round 207 found.** Four aarch64 groups that restart the machine failed. The generic timer's count goes on through a reset (QEMU's always), so uptime read from it did not fall at a restart. The Effector agent and the updater saw no restart, and a trial boot's deadline had passed before init started.
- **The fix (9617b5aa7).** `clock::now_ns()` counts from the count at its first reading in this boot, as x86 counts from its TSC base; `due_at` adds that base back. The kernel stays at 8780 lines. No ABI change.
- **The rest** is as the request of 0307Z said: a sleep or deadline before aarch64's next tick ends on time, and `kbench` holds `sleep 1 ms` and a 1 ms receive below 8 ms.

**Tested** on 9617b5aa7, each group after `build (aarch64)`:
- through Effector, all passed: the cable with no words on x32 (561 s), an update through the link on acc1 (672 s), the updater and the modes on acc2 (1323 s), a developer's release through the Effector agent on pcu (270 s);
- in this session's container (QEMU 8.2.2, 4 vCPUs): two resets through QMP, after each of which uptime started again (about 1 s at the prompt, 9 s from the reset); the aarch64 `bench` suite passed.
- In `fast-test` since 985b8c184.
