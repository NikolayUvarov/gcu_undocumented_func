# 264-NET-0118 — More sockets and TLS sessions, with a reserve that a program cannot take from the services

**Type:** `netstack`, `tls` · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) · **Constitution:** MC-5.2, MC-11.6, MC-12.3

**Asked by:** DEV, 2026-12-11, part 2 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

- `netstack` holds `SOCKETS = 32` for all its clients together, and `tls` holds `SESSIONS = 16`.
- A browser opens several HTTPS connections at once, to several origins. It would run out of sessions, or take the sockets that `timed`, `effector` and `sshd` need.

## Plan

1. **Raise both bounds,** within the services' memory quotas.
2. **Keep a reserve.** A client that is not a boot service holds at most its own share, and a part of each pool stays for the boot services (MC-5.2).
3. **Refuse plainly.** A refusal at the bound is an explicit error that names the bound, not a stall. The bounds and the reserve are written in `docs/`.

## Acceptance criteria

- [ ] A QEMU test in which one program opens connections until it is refused. The `timed` and `effector` checks then still connect.
- [ ] The network and TLS suites pass.

## Related

- [264-NET-0117](264-NET-0117-resolve-under-a-browse-grant.md).
