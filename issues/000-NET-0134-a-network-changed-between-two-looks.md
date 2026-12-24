# 000-NET-0134 — A station that left and joined between two looks of the stack is seen to have gone down

**Type:** `wlan` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** D / 550 · **Constitution:** MC-6.3, MC-12.1

**Found by:** NET, from a check of [100005-NET-0132](100005-NET-0132-a-lost-lease-said.md) that failed once in round 256's gate

## Problem

- `netstack` asks each card's `net::info` once a second (`watch_link`). A link seen to go down and come back makes it ask DHCP whether the address is still its own (801-NET-0089).
- `wlan` answers with the state of that moment. A station that leaves one network and is joined to another within the second is up at both looks, so the stack sees nothing. It keeps the old network's address, gateway and DNS until the lease's renewal, hours later, and the connection does not work.
- In QEMU with `wlansim`, `wifi leave` and the `wifi join` after it left the link down for about a second: of two runs with the logs kept, the stack saw it down in a single look in both (0.7 and 0.9 s after `LEFT THE NETWORK`, and up again at the next look). In the gate's failed run the lease the check waited for never ended, which fits a look that saw nothing. That run's log was not kept, so this is inferred.
- A person who picks another network in `wifi`'s window can be as quick: the join of a network already scanned needs only the handshake.

## Plan

`wlan` remembers that the link went down since it last told the stack "up", and tells it so once: the next `info` of the stack answers `no-device`, as for a station not joined, and the one after it tells the new link. The stack then does what it does for any link that came back. `idl/net.wit` does not change, and a client that only reads the card (`BADGE_COUNTERS`) is answered with the state of the moment and changes nothing.

## Acceptance criteria

- [x] Host tests: a link that fell and came back between two looks is told down once and then up; one that did not fall is told up each time; an answer that did not reach the stack is given again.
- [x] QEMU: `slow_radio_check`'s `wifi leave` and join are always seen by the stack as `LINK DOWN` and `LINK UP`, ten runs in a row.
- [ ] The `net` suite passes on both architectures. x86-64 passed (below); aarch64 waits for the landing round's gate.

## Progress, 2026-12-24

- **Made:** `wlan/src/seen.rs`, asked by `wlan` each turn and at each look of the stack.
- **Host:** `tests/wlan_seen_host.rs`, 4 tests passed.
- **QEMU, x86-64** (this session's container, QEMU 8.2.2 under TCG, 2 GiB, three or four machines at once on 4 CPUs), `slow_radio_check` with 100005-NET-0132 and 000-NET-0133 on the same tree: ten runs of ten passed.
  - Four of them joined at once after `wifi leave`, without waiting for the stack's `LINK DOWN`. That is how the gate's failed run went.
  - Six ran the check as it stands on 100005-NET-0132's branch, which waits for the line.
- **The whole `net` suite,** x86-64, the same container and tree (48c4b4885), 4 CPUs and 512 MiB: passed in 1392 s, 54 checks.
- **Not run:** aarch64, and a station that changes to another network. `wlansim` has one access point, so what was seen is the same network left and joined again.

## Related

[801-NET-0089](801-NET-0089-a-card-back-within-seconds-keeps-its-lease-and-connections.md) (the hold), [100005-NET-0131](100005-NET-0131-a-dead-radio-withdraws-the-link.md), [100005-NET-0132](100005-NET-0132-a-lost-lease-said.md).
