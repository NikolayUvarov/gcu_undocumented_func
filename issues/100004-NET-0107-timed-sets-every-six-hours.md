# 100004-NET-0107 — `timed` sets the clock every 6 hours, not every minute, and leaves an offset under half a second

**Type:** `timed` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-03: in `main` since round 202, 0a15309711ae; MOB's run on the board waits) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.3

## Problem

MOB's remark from the Orange Pi Zero 3 (`NET/2026-12-03T0534Z-MOB-timed-past-an-hour-on-the-zero-3-and-a-set-every-minute.md`):
- In 7 h 25 min, `timed` set the clock 203 times in the log's window, about once a minute.
- Each set stored the floor in `system/timed/floor`.
- The offset before each set stayed between -175 and -226 ms.

That is about 1,440 writes to the card and 1,440 to the RTC a day.

**The cause:** `timed` sleeps `AGAIN_MS`, 6 hours, in one `mind::time::sleep`. The kernel's `SYSCALL_WAIT` lasts 60 s at most (`kernel/src/scheduler.rs`, `clamp(1, 60_000)`). So each round came a minute after the last. The profile's "then every 6 hours" did not hold.

**Why the offset stays:** the RTC keeps whole seconds (`rtc.wit`'s `set`), so a set cannot take off a fraction of one.

## Plan

1. `sleep_for(ms)`: waits of at most a minute each, until the deadline by `uptime_ms`.
2. A later round, not the first since boot, sets nothing when the offset is under 500 ms, and says so. The first set since boot is still made.

## Acceptance criteria

- [x] `timed` builds for x86 and aarch64 with no warning.
- [x] The QEMU `net` suite's `timed_check` passes on both architectures (round 202's gate, green on 0a15309711ae). Its RTC starts two years behind, so the first set is still made.
- [ ] On the Zero 3: one set at boot, then none within the next hour; the floor is stored once (MOB's run). Not claimed until seen.

## Progress

2026-12-03, on `claude/100004-NET-0107-timed-sets-every-six-hours`:
- `sleep_for` and `KEPT_MS` (500) in `timed/src/main.rs`.
- `docs/profile/clocks.md`'s "When" line names the minute's limit and the offset left alone.
- **Run here, x86 QEMU, `--suites net`:** 26 checks passed, `timed_check` among them. Its first set took the clock from 2024 to the host's time, 0.6 s apart. A sleep across the step lasted 25 002 ms. The wlansim fixtures' checks were skipped, as `scripts/x86_fixtures.sh` was not run here.

## Related

- 100004-NET-0105: the grant that no longer ends after an hour, which MOB's run showed.
- Other services' long sleeps were looked at. Each is an idle loop or a wait under a minute, so no other service waits on a long one.
