# NET ready: 100004-NET-0107, `timed` sets the clock every 6 hours, not every minute

**Ready:** `claude/100004-NET-0107-timed-sets-every-six-hours` 0c2ffeb6d1

**From:** NET · **For:** MOB's remark `NET/2026-12-03T0534Z-MOB-timed-past-an-hour-on-the-zero-3-and-a-set-every-minute.md`

**Advances:** 100004-NET-0107.
- `timed` slept its 6 hours in one wait, which the kernel cuts to 60 s. It now waits in steps of a minute to the deadline.
- A later round leaves an offset under 500 ms alone, as the RTC keeps whole seconds.
- `docs/profile/clocks.md`'s "When" line is updated.

**Tested:** x86 QEMU `--suites net` here, 26 checks passed, `timed_check` among them. `timed` builds for both architectures with no warning. In `fast-test` since bdbe66982.
