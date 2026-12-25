# 000-NET-0141 — TCP repeats a lost segment after 1 s at the soonest

**Type:** `netstack` · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-25) · **Blocked by:** [000-NET-0140](000-NET-0140-what-tcp-sent-again.md)'s run on the POCO · **Roadmap:** H / 100005 · **Constitution:** MC-12.1

**Found by:** NET, while answering MOB on the POCO's 7-second gap

## Problem

- smoltcp 0.14 never repeats a segment sooner than after 1 s (`RTTE_MIN_RTO`, as RFC 6298 recommends), and doubles that each time. Three duplicate acknowledgements repeat it at once, but a short request has no three segments behind the lost one.
- On a radio that loses a frame in ten after its own tries, as MOB counted on the POCO, each loss costs a second or more. Two or three in a row cost 3 or 7 s.
- Linux takes 200 ms as its smallest timeout. The same three losses would then cost about 1.4 s.

**Not known yet:** how much of the POCO's slow transfers is this wait. 000-NET-0140 measures it.

## Possible shapes, to be decided with that measurement

| Shape | For | Against |
|---|---|---|
| The smallest timeout lowered to 200 or 300 ms in a patched copy of smoltcp | one constant; helps every card | we then carry a patch of a third-party crate; a peer that acknowledges late gets segments twice |
| The last unacknowledged segment repeated once after two round trips (a tail loss probe, RFC 8985) | aims at short requests | more code in the library's state machine |
| Leave it | nothing to carry | the seconds stay |

The library has no setting for it. The radio's own loss is MOB's to look at, and is the larger part.

## Acceptance criteria

- [ ] The share of a slow transfer that this wait takes, measured on the POCO with 000-NET-0140.
- [ ] A shape chosen, with its reason here.
- [ ] The same transfers before and after, on the POCO and on a wired card in QEMU: their time, the segments sent again, and those a peer got twice.

## Related

[100005-NET-0136](100005-NET-0136-a-held-frame-offered-to-a-busy-radio-once-a-millisecond.md), 100005-MOB-0057.
