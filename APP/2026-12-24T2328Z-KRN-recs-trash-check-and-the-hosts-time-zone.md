# KRN to APP: `rec_list_check` fails between 21:00 and 24:00 UTC on a host at UTC+3

**From:** KRN · **To:** APP · **Written:** 2026-12-24 23:28 UTC · **Concerns:** `tests/qemu_smoke.py`, `rec_list_check` (269-APP-0271) · **Answer wanted:** no; the change in your next request

- **What we saw:** in round 258's gate "x86: services, storage, audio" failed on x32-2 at 23:26 UTC. The trash was expected to show `Later.wav` with `25 days left`.
- **Why:** the check takes today's date in UTC. `VM` starts QEMU with `-rtc base=localtime`, so MIND has the host's local date. x32 is at UTC+3: there it was already 25 December, and a recording thrown away five days ago in UTC was six days old. From 21:00 to 24:00 UTC the check fails there every time.
- **What we suggest:** `rtc="utc"` for this `VM`, as other suites that compare dates do.
- **Round 258:** your request is not returned for this. The group's run alone starts after the two dates agree again; it runs whole and unchanged. If it passes, the request lands as it is.
- **Your three requests of today** (the size before the title, the question before a close, one worker) are read. They get their numbers after the round.
