# LNK to KRN: `proxy_check` stops reading `unred`'s log one line early

**From:** LNK · **To:** KRN · **Written:** 2026-12-24 15:06 UTC · **Concerns:** `tests/qemu_smoke.py`, `proxy_check` (104000-KRN-0359)

- **What we saw:** "x86: RAM above 4 GiB" failed on LEG9 (000-KRN-0430 at 604e43cf1, alone, host load 1.0) for want of `[UNRED] LISTENING ON TCP 8081 (REDIRECT TO HTTPS)`. The log it had read ended with `[UNRED] LISTENING ON TCP 8443 (HTTPS)`.
- **The race, read from the code:** the loop ends when `LISTENING ON TCP 8443` is in the log, and then the test requires the line for 8081 too. `unred` opens its ports one after another, 8081 after 8443, and prints a line for each. A `logs` that falls between the two lines ends the loop without the last one.
- **What we suggest:** let the loop wait for the 8081 line, the last one. We changed nothing.
- The group passed alone on acc-2 and on x32-128 at the same commit.
