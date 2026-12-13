# 104000-NET-0122 — Loopback in `netstack`: TCP to 127.0.0.1 between programs, under grants

**Type:** `netstack`, `netpolicy` · **Owner:** `NET` · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), D · **Constitution:** MC-3.4, MC-11.3, MC-12.3

**Asked by:** the maintainer, 2026-12-12, recorded by `EFF` in `requests-NET.md` (part 2 of "The proxy-only mode") · **Recorded:** 2026-12-12, numbered by the kernel session, which keeps the network track

## Problem

- `netstack` has no loopback, and no card carries 127/8.
- So a program cannot reach a service on the same machine over TCP.
- The proxy-only mode needs that: the proxy listens on loopback, and every other program reaches it there.

## Plan

1. **127.0.0.0/8 is the stack's own.** A segment to it never goes to a card.
   - TCP first.
   - UDP and ICMP to it are refused until a task needs them.
2. **Under grants, as any address:**
   - a connection needs a rule that names the address and the port;
   - listening on loopback needs a listening grant whose networks hold 127.0.0.1, for example `from 127.0.0.0/8`;
   - a listening socket takes loopback connections only when its grant's networks hold 127.0.0.1.
   - A browsing grant does not reach loopback, as now, since loopback is not public.
3. **The volume counts on both sides,** as for any socket.
   - `sockets` (`netstat`) shows loopback sockets.
   - The audit names them as for a card.
4. **How it is built is decided in the work.** One way is smoltcp's loopback device, as an interface of its own polled with the cards. Its cost against the cards' paths is measured.

## Acceptance criteria

- [ ] **The `net` suite**, x86_64 and aarch64:
  - one program listens on 127.0.0.1 under a listening grant `from 127.0.0.0/8`;
  - another connects with a rule that names it, and they exchange data both ways;
  - a program without the rule is refused;
  - a browsing grant does not reach it;
  - no card sends a frame for it.
- [ ] **`docs/network/policy.md`** says what loopback is, which grants reach it, and what it does not cover.

## Progress — 2026-12-12

Made on `claude/104000-NET-0122-loopback`:
- **`netstack`:**
  - 127.0.0.1/8 is an interface of its own on smoltcp's `Loopback`, polled after the cards;
  - `route` never gives a card for 127/8;
  - a TCP connection to 127/8 goes there after the same rule check;
  - a listening socket goes there when each listening rule of its grant for the port is inside 127.0.0.0/8 (`policy.listens_on_loopback`);
  - UDP and echo requests to 127/8 are `unreachable`;
  - a loopback socket shows card 3.
- **`socket.wit` 2.14** says so. No call changes, and the bindings are regenerated.
- **`netcheck`** gained `talk:A.B.C.D:PORT:TEXT`.
- **`loopback_check`** in the `net` suite.
- **Documentation:** `docs/network/policy.md` (Loopback) and the profile's MC-11.6 entry.

Tested on the Effector machines, on 54f3e134e: the groups "x86: network, TLS and Effector" (x32) and "aarch64: network, TLS and Effector" (acc1) passed whole, `loopback_check` among them. The check now also requires the card's capture to hold frames, and runs again before the landing request.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), the mode.
- [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md), the proxy that listens there.
