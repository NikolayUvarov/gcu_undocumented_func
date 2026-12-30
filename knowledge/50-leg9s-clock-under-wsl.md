# LEG9's clock: slow by about 5 % and stepped every half minute, until `systemd-timesyncd` was switched off on 2026-12-26

Measured on 2026-12-25 on LEG9 (WSL2, Linux 6.6.87.2-microsoft-standard-WSL2, clocksource `tsc`), by LNK, for 000-LNK-0064. All commands only read. Nothing on the machine was changed.

## What is known

- **The wall clock steps forward by about 1.6 s every 32 to 34 s.** Sampling `CLOCK_REALTIME - CLOCK_MONOTONIC` every 50 ms for 108 s gave +1.592, +1.590, +1.599 and +1.598 s, 34 s apart.
- **`CLOCK_MONOTONIC` is slow as well, not only the wall clock.** `CLOCK_MONOTONIC_RAW` is right.

| Measured over | `REALTIME` | `MONOTONIC` | `MONOTONIC_RAW` | MONOTONIC against true time |
|---|---|---|---|---|
| five whole periods between steps | 169.149 s | 161.253 s | 169.144 s | 0.9533 |
| 75 s, 04:09 UTC (the coordinating session) | — | 75.014 s | 78.797 s | 0.9520 |

- **The processor's counter runs at 3072.0 MHz** by `CLOCK_MONOTONIC_RAW` over 34 s (`rdtsc`), and at 3227.9 MHz by `CLOCK_MONOTONIC`.
- **The kernel's `tick` (`adjtimex` with `modes` 0) is not a fixed wrong value.** It changed 17 times in 95 s, between 9188 and 10241 (10000 is right), in a pattern that repeats about every 33 s. A single reading says little: 9538 and 9387 were read minutes apart. The coordinating session, in 70 s of its own, saw it change five times, all between 9522 and 9526, so the swing is not always as wide.
- **It is not new.** `journalctl | grep 'Clock change detected'` (systemd-resolved) counts 1640 on 2026-12-22, 2197 on the 23rd, 1779 on the 24th; the first is of 2026-08-11.
- `systemd-timesyncd` is active in the distribution and polls every 32 s; `/dev/ptp_hyperv` is there.
- **Windows' own clock is behind internet time**, by 0.88 s at 04:18 UTC (the coordinating session: `w32tm /stripchart` against ntp.ubuntu.com, three samples, +0.887, +0.883 and +0.885 s). Windows' time service (`w32time`) is stopped.

## What is not known

- **What writes the `tick`.** Inferred, not seen: two sources disagree. `systemd-timesyncd` steps Linux to internet time, and a second program pulls it back towards Windows' clock, through `/dev/ptp_hyperv`. No such program is in the distribution's process list. It may run in WSL's own system distribution, which could not be looked into: `wsl --system` is refused there, as GUI applications are disabled (WSL 2.6.1).
- **Why a step is 1.6 s** when Windows is only 0.88 s behind.
- **Who set Windows' clock on 2026-12-25** (below): a person or Windows itself.

## The steps stopped after Windows' clock was set, and came back

- **2026-12-25, 16:51:41 UTC:** Windows' System log (Kernel-General, event 1) has the clock set by `svchost.exe` as LOCAL SERVICE, the account its time service uses.
- **17:01:03 UTC:** the last step in the Linux journal, about nine minutes later. Until then there was one every 33 to 35 s.
- **19:21 UTC:** over 60 s `REALTIME`, `MONOTONIC` and `MONOTONIC_RAW` agreed to 0.1 ms; one reading of `tick` gave 9999.
- **19:22 UTC:** Windows was 0.06 to 0.07 s behind internet time (three samples of the coordinating session), against 0.88 s in the morning.
- **2026-12-26, 04:18 UTC:** the steps came back, 11 hours after the last one. At first there were two in an hour; from 06:00 UTC there were 106 to 110 an hour, one every 33 s.
- **09:10 UTC that day:** over 105.0 s by `MONOTONIC_RAW`, `MONOTONIC` counted 103.0 s (1.9 % slow), and the wall clock stepped four times by 0.58 to 0.65 s. So both faults were about a third of the size measured on the 25th.
- **09:12 UTC that day** (the coordinating session, reading only): Windows was 0.37 to 0.38 s behind internet time. `w32time` was stopped, and `systemd-timesyncd` polled every 32 s with an offset of +0.64 s.
- **So setting Windows' clock once held for about half a day.** With `w32time` stopped it drifts again.
- This fits the inferred cause: the fault stops when Windows is right and grows as it falls behind. It does not show it: what writes the `tick` has still not been seen.
- To notice the steps: `journalctl | grep 'Clock change detected'`. **Look there on the day of a measurement;** the size of the fault changes from day to day.
- What was measured on LEG9 before 17:01 UTC on the 25th keeps the error described above.

## The steps ended when `systemd-timesyncd` was switched off (2026-12-26)

- **On 2026-12-26 the maintainer stopped and masked `systemd-timesyncd`** in the distribution. The journal's last step is of 09:37:40 UTC that day.
- **2026-12-30, 08:11 UTC:** no step in the journal since then, over almost four days and a restart of WSL on the 28th. Over 40.0 s by `MONOTONIC_RAW`, `MONOTONIC` and `REALTIME` kept the same rate to 1 in 100 000.
- So one of the two sources that disagreed was `systemd-timesyncd`. The other is still not seen by name; it now keeps Linux at Windows' time alone.
- **The price:** Linux' wall clock is as wrong as Windows' is. With `w32time` stopped, Windows was 0.06 s behind on the 25th and 0.37 s about fourteen hours later. Compare it with internet time before a measurement across machines.

## What it does to tests and figures

- **Timeouts are longer than they say:** `time.monotonic()`, bash's `SECONDS` and `sleep` count `CLOCK_MONOTONIC`, so 60 s last about 63.
- **A QEMU guest calibrates its counter against that clock.** The guests of that day's runs printed 3221 to 3309 MHz ("the monotonic clock" in `check`) where 3072 is right. A duration a guest prints is then 5 to 7 % too short. A ratio of two durations of the same guest is hardly touched.
- **The guest's RTC follows the host's wall clock and takes its steps.** `check` waits 1.2 s and wants the RTC to move by 1 or 2 s, so a step in that wait fails it. With one step in about 33 s, that is about one run in 25.
  - Seen once, on 2026-12-25: "the RTC advances: 3 s in 1.21 s", right after the guest printed the date 07:05:32. The host's journal has `07:05:35.966840 … Clock change detected`. That this step fell into the wait is inferred from the two times.

## How to measure here

The fault is over since 2026-12-26 (above). These rules hold if the steps come back, and for reading older figures.

- Use `CLOCK_MONOTONIC_RAW` (`time.clock_gettime(time.CLOCK_MONOTONIC_RAW)`) or the processor's counter at 3072.0 MHz.
- When a check of time fails on LEG9, compare its moment with the journal's steps before looking for a cause in the code.
- To see the steps: sample `CLOCK_REALTIME - CLOCK_MONOTONIC` and print each change above 20 ms.
