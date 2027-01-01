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
- [x] The board: how long frames waited before (image RI15), and with the change (RI16). No frame waited in either (below).
- Not met: "no call goes unanswered with the change". Under a steady stream calls do go unanswered, and the wait for buffers is not why. That is 205-NET-0149's subject.

## The board

Two bench images of the evening of 2026-12-31, the same access point on channel 8, a counter around the wait in the driver.

| Image | Frames sent in the busiest minutes | Waited 1 ms or more for buffers | The longest look at the buffers |
|---|---|---|---|
| RI15, before the change | 705 | 0 | 26 us |
| RI16, with it | 2085 to 3727 | 0 | 27 us |
| RI17, with it, at 5220 MHz | 11916 | 0 | 27 us |

- So the chip never ran out of buffers in these runs. The change has not been exercised on the board: it bounds a wait that the code allowed and that was not seen.
- With pings alone no call went unanswered: RI15's five minutes, RI16's last three.
- In every minute of `netbench` 9 to 24 calls did, in RI16 and in RI17. `netstack` was then at its limit of 2000 ms in 5 s for the card, about 2.4 ms a frame. RI15 had no `netbench`, so these minutes have nothing to be compared with.
- The two unanswered calls of RI11 and RI13 are not explained by this.

## Related

[205-DRV-0194](205-DRV-0194-a-join-with-no-answer-asked-once-more.md), [205-DRV-0193](205-DRV-0193-the-a733s-radio-bus-at-its-full-clock.md), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
