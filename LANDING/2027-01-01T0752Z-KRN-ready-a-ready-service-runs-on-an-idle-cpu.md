# KRN to LANDING: a service that is ready behind another one's slice runs on an idle CPU

**Ready:** `claude/000-KRN-0484-a-ready-service-runs-on-an-idle-cpu` 95572453f127

**Written:** 2027-01-01 07:52 UTC · for the round after 2027-01-01 19:00 UTC

**Closes** 000-KRN-0484 (asked by DRV). The scheduler alone: a ready system-band task moves to an idle CPU as an application does, while the task before it goes on running. No system call and no interface changes, and the kernel stays within its size budget.

**Tested** (trial trees of 2027-01-01, no gate):
- every group of the gate that has a QEMU suite passed with this change on acc-1, acc-2 and x32-128, over six trees; the three that failed in the first had faults of their own, mended in 000-KRN-0488 and 000-KRN-0493;
- one CPU: "x86: one CPU", and `smp` and `normal` on aarch64;
- `kbench ipc`, three runs in turn on x86-64: 210 µs before, 214 µs with it, 223 µs before again;
- the A733 (DRV, 2026-12-31, one run of each image): waits late behind another task in minutes 1 and 2 went from 4295 and 2592 to 0.
