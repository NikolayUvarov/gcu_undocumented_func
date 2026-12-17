# 104000-PRX-0006 — proxy_check's guest clock in UTC, so the test CA's certificates are valid on a host west of UTC

**Type:** test · **Owner:** `PRX` · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [104000-PRX-0002](104000-PRX-0002-the-reverse-proxy.md) · **Constitution:** MC-12.1

**Reported by:** KRN, `PRX/2026-12-17T0023Z-KRN-proxy-checks-https-upstream-fails-on-a-host-west-of-utc.md` (round 245's gate r245c).

## Problem

- **What failed.** In round 245's gate, both aarch64 network groups on pcu failed at `proxy_check`'s https upstream: `502 the host refused the connection, or its certificate`.
  - On x32 they passed.
- **The cause, reproduced on LEG9** with `TZ=America/Denver`:
  - `VM` starts QEMU with `-rtc base=localtime` by default, so on a host west of UTC the guest's clock runs behind UTC;
  - the test CA's leaf starts now (`openssl … -days 2`), so the guest sees it as not yet valid;
  - `tls` refuses it: `CERTIFICATE NotValidYet { time: 1797441874, not_before: 1797467064 }`, seven hours apart.

## Plan

1. `proxy_check`'s `VM(…)` takes `rtc="utc"`, as 52 other checks' VMs do.
2. When the https upstream fails, its assertion includes `tls`'s log, so a refusal names its reason.

## Acceptance criteria

- [x] `--suites proxy` with `TZ=America/Denver`, x86_64: it failed before the change (NotValidYet) and passes after it (LEG9, 2026-12-17).
- [x] The same on aarch64: passes with the change (LEG9, 2026-12-17).
- [ ] The gate's aarch64 network groups on pcu.

## Related

[104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done), whose branch rewrites `proxy_check` for `unred` as a boot service and needs the same `rtc="utc"`.
