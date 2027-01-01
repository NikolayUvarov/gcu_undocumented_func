# 205-DRV-0194: a join the AIC8800's firmware ends with no access point's word is asked for once more

**Type:** Improvement · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-DRV-0193 in `main` · **Roadmap:** H / 205 · **Constitution:** MC-6.4, MC-12.1

## Problem

On the Orange Pi 4 Pro one join in four of a 5 GHz network ends 0.41 s after the firmware began to associate, with status 1 and no BSS named. No access point refused it: such a refusal has its own status and names the BSS. The next join of the same network always worked.

The twelve board runs of 2026-12-31 (RI1 to RI13), every join with the firmware's own message 0x0044 as its start:

| Channel | Joins | Ended with status 1 | From 0x0044 to that end | From 0x0044 to an association |
|---|---|---|---|---|
| 5220 MHz | 15 | 4 | 0.411 s, all four | 3 to 25 ms |
| 2447 MHz | 20 | 0 | | 6 to 10 ms |

The driver told `wlan` that the join was refused. `wlan` then set the access point aside and scanned again, so the network came 18 to 19 s later.

The cause inside the firmware or in the air is not known. 0.41 s is about 400 of 802.11's time units, so one frame of the exchange may have been lost and not sent again (a guess).

## Plan

1. The driver keeps the join's request until the join is over. It holds no key.
2. An SM_CONNECT_IND with status 1 and a BSSID of zeros, while the join is under way, is answered with the same request once more. Nothing is said to `wlan` yet.
3. The second such answer is the refusal it was before, with the same cause and status. So is any other status, and one that names a BSS.
4. The join's deadline of 10 s runs from its first request. Leaving works between the two as during one.

An access point that is gone gives the same status. Such a join now takes the firmware twice its time before it is refused, 1.8 s where it was 0.9.

## Acceptance criteria

- [x] Host tests: the same request once more, then the handshake and the link with one event; two such ends give one refusal, and the next join has a repeat of its own; no repeat for another status or a named BSS; leaving and the deadline between the two (`aic8800/src/radio/tests.rs`, two tests; both fail without the repeat).
- [x] The board: forty joins at 5 GHz in one boot; how many the firmware ended so, and what the repeat of each gave. None ended so, and no repeat was sent (below). So the repeat has only the host tests behind it.

## The board

One boot of the bench image RI17 on the evening of 2026-12-31, the same access point at 5220 MHz: one join and then forty more, each left 2.5 s after its gateway had answered.

- All 41 ended with status 0, 2 to 9 ms after 0x0044. All forty of the series had their gateway.
- With the earlier runs that is 4 ends with status 1 in 56 joins at 5220 MHz. The four were all among the first 15. The images differ (this one holds 205-DRV-0195, 0196 and 205-NET-0146 as well), and so does the hour. Which of it matters is not known.
- At 2447 MHz two more runs of that evening add 42 joins without one, which makes 62.

**Not shown:** a repeat on the board, and what it gives there. The driver says `SM_CONNECT_REQ ONCE MORE` in its log when it sends one.

## Related

[205-DRV-0193](205-DRV-0193-the-a733s-radio-bus-at-its-full-clock.md), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
