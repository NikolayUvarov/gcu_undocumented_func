# 000-NET-0139 — A host name whose lookup had no answer is asked again, not left out of a boot service's grant

**Type:** service (`netpolicy`, `netstack`) · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** II / 000 · **Constitution:** MC-11.6, MC-12.3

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
2. `netpolicy` keeps a boot service's line whose lookup had no answer, as it keeps one that waits for the network. It asks again after 2 s, then each time after twice as long, to 256 s at most: a lookup holds the broker for up to 3 s. One silent lookup ends the pass, so the other names do not hold it as long again.
3. A name that does not exist still leaves the line out, and so does a timeout for a program that is no boot service: its next start asks again. An answer that is a fault of the name server (`SERVFAIL`, for one) counts as none.

## Acceptance criteria

- [x] A host test: when a query goes again, and when a name without an answer is looked up again.
- [x] In QEMU, a DNS server that keeps silent for one of two names at first: `timed` sets the clock by both servers without a restart. With the services before, the same check fails.
- [x] The network groups pass on both architectures.

## Progress, 2026-12-25

Made on `claude/000-NET-0139-a-lookup-without-an-answer`: `netpolicy/src/again.rs` and its use in the broker, the second query in `netstack`, `tests/names_again_host.rs` (4 tests), and `silent_resolver_check` in the `net` suite.

- **The services before, the new check** (this session's container, x86-64, QEMU 8.2.2, TCG): it fails. `timed` says `FEWER THAN 2 ANSWERS (1 OF 1 ANSWERED)` every 11 s, and the clock is not set in 90 s.
- **The services with the change:** it passes, and a query whose first copy is lost is answered on its second.
- **"x86: network, TLS and Effector" with the change** passed at a18594f5b6 in the same container, 3407 s.
- **On aarch64,** at ccfd5f6aff (the same code with round 260's `main`), QEMU under TCG on the gate's machines: "network, TLS and Effector" passed on x32 in 2009 s, the new check among its lines; "network above 4 GiB" on acc2 in 875 s; "the communication clients and the agents" on acc1 in 464 s.
- **When every name is silent,** `init` helped before: the grant was refused, and 24 s later `init` started `timed` again. So the fault showed only when some names had answers.

## Related

[111-NET-0074](../issues-done/111-NET-0074-a-grants-host-names.done), [351-NET-0003](../issues-done/351-NET-0003-names-in-the-network-policy.done), [000-NET-0138](../issues-done/000-NET-0138-the-stacks-first-look-for-a-card.done).
