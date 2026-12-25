# 000-NET-0141 — TCP repeats a lost segment after 1 s at the soonest

**Type:** `netstack` · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-25) · **Blocked by:** MOB's word on how the POCO's losses follow each other · **Roadmap:** H / 100005 · **Constitution:** MC-12.1

**Found by:** NET, while answering MOB on the POCO's 7-second gap

## Problem

- smoltcp 0.14 never repeats a segment sooner than after 1 s (`RTTE_MIN_RTO`, as RFC 6298 recommends), and doubles that each time. Three duplicate acknowledgements repeat it at once, but a short request has no three segments behind the lost one.
- On a radio that loses a frame in ten after its own tries, as MOB counted on the POCO, each loss costs a second or more. Two or three in a row cost 3 or 7 s.
- Linux takes 200 ms as its smallest timeout. The same three losses would then cost about 1.4 s.

**Measured on the POCO** (MOB's A138, 2026-12-25): the pauses between a stream's frames are this wait, to 0.5 ms. In one minute 34 segments were sent again, after 49,121 ms in all without a send, over several connections. The share of one transfer is not known.

## Possible shapes

| Shape | For | Against |
|---|---|---|
| The smallest timeout lowered to 200 or 300 ms in a patched copy of smoltcp | one constant; helps every card | we then carry a patch of a third-party crate; a peer that acknowledges late gets segments twice |
| The last unacknowledged segment repeated once after two round trips (a tail loss probe, RFC 8985) | aims at short requests | more code in the library's state machine |
| Leave it | nothing to carry | the seconds stay |
| The radio's driver repeats a frame reported without an ACK once, before the next one | the driver knows of the loss at once, and which frame it was; nothing changes for other cards | MOB's code; only for radios that report it |

The library has no setting for it. The radio's own loss is MOB's to look at, and is the larger part.

## A model of the shapes (2026-12-25)

Two smoltcp stacks in virtual time over a radio with the POCO's losses, a 40 KB upload ([knowledge/55](../knowledge/55-tcp-over-a-radio-that-loses-frames.md)). It is a model and no evidence for a board.

- The driver's repeat halves the mean time (2,930 to 1,378 ms) and the 95 % time (8,054 to 2,912 ms), and the peer gets fewer segments twice.
- A smallest timeout of 300 ms gives 1,872 and 4,129 ms, with more segments sent twice. The probe gives less.
- With the driver's repeat, a lower timeout makes it worse.

**NET's proposal:** smoltcp stays as it is, and the driver's repeat is tried first, by MOB, on the POCO. The timeout comes back only if seconds remain after that. Whether a repeat helps at all depends on how the losses follow each other in time, which MOB's logs can tell.

## Acceptance criteria

- [x] The wait measured on the POCO with 000-NET-0140 (A138).
- [ ] How often a frame is lost after a loss, by the time between them (MOB's logs).
- [ ] A shape chosen, with its reason here.
- [ ] The same transfers before and after, on the POCO and on a wired card in QEMU: their time, the segments sent again, and those a peer got twice.

## Related

[100005-NET-0136](100005-NET-0136-a-held-frame-offered-to-a-busy-radio-once-a-millisecond.md), 100005-MOB-0057.
