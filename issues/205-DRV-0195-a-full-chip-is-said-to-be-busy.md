# 205-DRV-0195: the A733's radio says at once that it takes no frame now

**Type:** Fault · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-DRV-0194 in `main` · **Roadmap:** H / 205 · **Constitution:** MC-2.5, MC-5.4

## Problem

A frame goes to the AIC8800 only while the chip has buffers free. When it has none, the driver waits for them inside the request, for up to a second. Meanwhile it reads nothing from the chip and answers nobody. `netstack` gives a card 250 ms of a turn, so its call ends unanswered and the card's visits are passed over.

`wlan` does not need that wait. It holds back up to 16 frames that a radio refused as busy and offers the oldest again every millisecond, for a second (801-NET-0095, 100004-NET-0103). `wlanfm.wit` has the answer: "busy: the firmware takes no frame now".

Seen on the Orange Pi 4 Pro on 2026-12-31: in RI11 and in RI13 one call unanswered in a minute, then 649 and 1028 visits passed over.

## Plan

1. A frame of the station's waits a millisecond at most, then the driver answers `busy`.
2. An answer of the WPA2 exchange still waits up to a second: nobody offers it again.
3. Messages to the firmware keep their own wait.

## Acceptance criteria

- [x] Host tests: `busy` within two milliseconds with no buffer free, a frame received meanwhile taken, the same frame sent once when buffers come free (`aic8800/src/radio/tests.rs`); the limit is the caller's (`tests/aic8800_proto_host.rs`).
- [ ] The board: how long frames waited before (image RI15), and that no call goes unanswered with the change (RI16).

## Related

[205-DRV-0194](205-DRV-0194-a-join-with-no-answer-asked-once-more.md), [205-DRV-0193](205-DRV-0193-the-a733s-radio-bus-at-its-full-clock.md), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
