# KRN ready: 000-KRN-0326, the x86 watchdog and panic test kernels stop at 20 s of uptime, not 20 s of ticks

**Ready:** `claude/000-KRN-0326-watchdog-test-by-the-monotonic-clock` 8c0db967e

**From:** KRN · **For:** round 202's `x86: the watchdog` that failed once on x32

**Advances:** 000-KRN-0326.
- The stop of the `watchdog-test` and `watchdog-late-test` kernels, and the `panic-test` kernel's second panic, are taken when uptime (the TSC, the clock `init` decides by) reaches 20 s.
- Before, they came when the 1 ms tick count did, and a busy host drops ticks.
- Only the test kernels' features change. aarch64 is unchanged.

**Tested:**
- The x86 kernel builds.
- The groups that boot these kernels (`x86: the watchdog`, `x86: boot, display, shell, memory, clock`, `x86: a release that loses the server, rolled back`) run in round 203's gate, with every other group.
- In `fast-test` since eb77b50bd.
