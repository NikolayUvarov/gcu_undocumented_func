# 000-KRN-0442 — The proxy's check reads `unred`'s log to the last port it opens

**Type:** test · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-12.1

**Found by:** LNK, 2026-12-24 (`KRN/2026-12-24T1506Z-LNK-proxy-check-stops-reading-one-line-early.md` on `internal-dev-messages`)

## Problem

`x86: RAM above 4 GiB` failed once on LEG9 (000-KRN-0430 at 604e43cf1) for want of `[UNRED] LISTENING ON TCP 8081 (REDIRECT TO HTTPS)`. The log that `proxy_check` had read ended with `[UNRED] LISTENING ON TCP 8443 (HTTPS)`.

Read in the code, not measured:

- `unred` opens its ports one after another (`unred/src/main.rs`): the forward proxy's, then the plain, the HTTPS and the redirect ones. It prints a line for each once it is open.
- `proxy_check` read the log until the line for 8443, and then required the one for 8081 too. A `logs` between the two lines ended the wait one line early.
- The check of the proxy-only mode waited for `LISTENING ON TCP 8443` and required ` (HTTPS)` after it. That line is its last one, but a line printed in pieces may be drained half at a time.

## Plan

Each wait ends with the last line that the check requires, in full. What the checks require stays as it is.

## Acceptance criteria

- [x] `x86: network, TLS and Effector` (`proxy_check`; 2,932 s) and `x86: services, storage, audio` (`proxy_service_check`, in `modes`; 1,474 s) pass (acc2, at 7f765722a).

## Related

[104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done)
