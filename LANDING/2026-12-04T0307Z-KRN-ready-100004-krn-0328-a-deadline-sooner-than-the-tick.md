# KRN ready: 100004-KRN-0328, a sleep or deadline before aarch64's next tick ends on time

**Ready:** `claude/100004-KRN-0328-a-deadline-sooner-than-the-tick` 17a399e53

**From:** KRN · **For:** the landing gate

**Advances:** 100004-KRN-0328 (MOB's report from the Zero Plus2: `wlan`'s 1 ms wait and the ping end on 10 ms ticks).
- **The clock.** aarch64's uptime in milliseconds reads the counter, not the ticks, so an IPC deadline can end between two ticks.
- **The timer.** The boot CPU's timer fires for the scheduler's nearest sleep or deadline when it comes before the next tick; another CPU wakes the boot CPU to arm it. Nothing is armed sooner unless a task waits for less than a tick, so an idle machine pays nothing.
- **x86 and the browser's kernel** keep their tick.
- **`kbench`'s `timer` group** times a receive with a 1 ms timeout; `kbench_check` holds it and `sleep 1 ms` below 8 ms on both architectures. `diag/quick.msh`'s `kbench timer ipc` gives 5 rows now.
- **The kernel** is 8780 lines, its budget. No ABI change.

**Tested** in this session's container (QEMU 8.2.2, 4 vCPUs):
- built for x86, aarch64 and wasm64 with no warning;
- the `bench` suite on both architectures passed: on aarch64 `sleep 1 ms` 1.24 ms and the 1 ms receive 996 µs at the median.
- In `fast-test` since f9c854db8.
