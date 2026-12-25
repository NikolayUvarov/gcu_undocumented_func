# 000-NET-0139 — A host name whose lookup had no answer is asked again, not left out of a boot service's grant

**Type:** service (`netpolicy`, `netstack`) · **Owner:** `NET` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** II / 000 · **Constitution:** MC-11.6, MC-12.3

**Found by:** KRN, on the way to 000-NET-0138 (2026-12-25)

## Problem

- `netpolicy` looks up the host names of a program's lines when it makes the grant. A lookup without an answer in 3 s is `NOT RESOLVED (Timeout)`, and the line's rule is left out of the grant.
- A boot service's grant lives as long as `init` keeps it, over the service's restarts too. So one late or lost DNS answer at the start takes that server away until the machine starts again.
- Only a lookup made with no network yet (`NoNetwork`) is kept and asked again (111-NET-0074).
- `netstack` sends a lookup's query once. A lost datagram is a timeout.

**Seen** in `socket_and_tls_reserve_check`, x86-64 at 936bbb86d2, QEMU 8.2.2 (TCG), the guest, the host's DNS server and the test all on one CPU:

- the first of `timed`'s four lookups took 2.5 s and the second had no answer in 3 s: `GRANT 65280 TO timed: 3 RULES`;
- `timed` could make keys with one of its two servers but not reach its time port: `THE GRANT DOES NOT REACH ITS NTP SERVER`, again after `svc stop timed` and `svc start timed`;
- so the clock was not set in 230 s, as `timed` needs two answers.

One run of two failed there. On x32 the same line came once, beside a full build of another lane (aarch64 at b043d09e38). With two CPUs it did not come in 24 runs, and not in 96 lookups with one CPU and nothing else running.

## Plan

1. `netstack` sends a waiting query again each second until its deadline.
2. `netpolicy` keeps a boot service's line whose lookup had no answer, as it keeps one that waits for the network. It asks again after 2 s, then each time after twice as long, to 64 s at most: a lookup holds the broker for up to 3 s.
3. An answer without an address still leaves the line out, and so does a timeout for a program that is no boot service: its next start asks again.

## Acceptance criteria

- [ ] A host test: a query without an answer is sent again; a boot service's line survives a timeout and gets its rule once the name resolves; one answered without an address does not.
- [ ] In QEMU, a DNS server that keeps silent for the first queries: `timed` sets the clock by both servers without a restart.
- [ ] The network groups pass on both architectures.

## Related

[111-NET-0074](../issues-done/111-NET-0074-a-grants-host-names.done), [351-NET-0003](../issues-done/351-NET-0003-names-in-the-network-policy.done), [000-NET-0138](../issues-done/000-NET-0138-the-stacks-first-look-for-a-card.done).
