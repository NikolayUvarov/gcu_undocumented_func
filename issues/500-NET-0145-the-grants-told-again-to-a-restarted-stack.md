# 500-NET-0145 — A network stack that is started again is told the grants again

**Type:** defect (`netpolicy`, `netstack`; `socket.wit` 2.19) · **Owner:** `NET` (numbered by it, written by the assurance track, `ASR/2026-12-31T1504Z-NET-the-grants-told-again-500-net-0145.md` on `internal-dev-messages`) · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** Assurance, "fault injection" · **Constitution:** MC-3.1, MC-6.3, MC-6.6

## Problem

`netstack` keeps the grants of `netpolicy` in its own memory. When it was started again, the broker told it the preferred card and the resolver, but no grant. So every program that was already running was refused each new connection (`denied`) for the rest of its run. For a boot service that meant no network until the next boot.

`docs/network/policy.md` said so, from the code. [500-ASR-0020](500-ASR-0020-services-stopped-under-their-clients.md)'s suite `svckill` showed it: no connection in 60 s.

## What is done

**The broker keeps each grant whole:** its rules with those the user allowed for the session, its listening ports, names and proxy, the end of its term as a time, and the volume used. It reads the volume from the stack once a second. When the stack does not know a grant that the broker holds, the stack was started again: a grant leaves the stack's list only when the broker drops it. Then the broker tells it, in this order:

1. the cards (preferred, out of use) and the resolver;
2. each live grant, under its own number, with the term and the volume that are left.

**A grant that is tied is first registered without a rule, then tied, and then given its rules.** So no other holder of a copy gets a connection meanwhile. For this `policy-set` on a grant that the stack holds keeps the tie (`socket.wit` 2.19). A new grant first drops what the stack may still hold under its number.

**A package helper's grant stays with the task that took it** (NET's review). It is armed with the helper's name, and only the stack learns which task used it first. `policy-usage` says that task now (`socket.wit` 2.19), and the broker keeps it beside the volume (`netpolicy/src/tie.rs`):

| The task the stack last named | After a restart of the stack |
|---|---|
| lives | the grant is tied to it |
| has ended | the grant ends, and is not told again |
| none yet | the grant is armed with the name again |

**Nothing comes back that had ended.** A grant that was revoked, ran out, or was ended by a change of the mode is out of the broker's list first. The term goes on while the stack is down.

**One log line for a restart:** `THE NETWORK STACK WAS STARTED ANEW: N OF M GRANTS TOLD AGAIN`. A grant the stack does not take whole is dropped there and told again a second later.

**The local ports start at a random number** (RFC 6056). The stack began at 49152 at each start. The connections after a restart then had the numbers of the ones before it, which the other side still held.

## The bounds

- **Until the grants are told, their programs are refused:** up to a second after the stack answers.
- **The volume:** each stop of the stack leaves at most the traffic since the last reading uncounted, a second's. A stack stopped again and again gives that away each time.
- **A helper that took its grant in the last second before the stop** is not known to the broker: its grant is armed with the name again.
- **A rule given for one connection** ("once") is gone, and a question the stack held is asked again by its program.
- **A connection** does not outlive the stack. Its program opens another.
- A restart of `netpolicy` itself is not part of this.

## Seen

QEMU x86-64, 4 CPUs, one stop of `netstack` by `kill` under a program that connects without a pause, one run each:

| | The program's next whole connection |
|---|---|
| `main`'s `netpolicy` | none in 60 s |
| the grants told again, local ports from 49152 | about 13 s after the stack answered |
| the grants told again, local ports from a random number | within 1.1 s of the stop |

In `svckill`'s runs of 33 stops, 6 of them `netstack`'s, the next whole connection of 1 MiB came at most 15.6 s after a call that failed (seeds 5020 and 702, on a machine that was building beside them).

## Acceptance criteria

- [x] A program that runs over a restart of `netstack` connects again under the same grant (`svckill`).
- [x] A grant revoked while the stack is down does not come back with it (`svckill`'s end), x86-64: seeds 5020 and 702.
- [x] The same on aarch64: `svckill`, seed 5020, 64 whole transfers and 6 broken ones, the next whole one within 4.0 s of each stop.
- [x] `policy-set` keeps the tie, and a dropped grant leaves none (`tests/netstack_policy_host.rs`).
- [x] A helper's grant goes back to its task, ends with it, or waits for the name (`tests/netpolicy_tie_host.rs`, `tests/netstack_policy_host.rs`).
- [x] NET's review (`ASR/2026-12-31T1533Z-NET-0145-reviewed-a-helpers-grant.md`): accepted, with the helper's grant changed as it asked; the new form accepted too (`ASR/2026-12-31T1711Z-KRN-0486-and-0145-accepted.md` on `internal-dev-messages`).
- [ ] The gate's groups with `svckill`, `net` and `tls`.

## Related

[500-ASR-0020](500-ASR-0020-services-stopped-under-their-clients.md) (the suite `svckill`); [750-NET-0014](../issues-done/750-NET-0014-the-bounds-of-a-flow.done); [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done); [264-NET-0117](../issues-done/264-NET-0117-resolve-under-a-browse-grant.done) and [264-LBD-0003](../issues-done/264-LBD-0003-ladybird-in-wm-and-requestserver.done) (a grant tied to a process or a helper).
