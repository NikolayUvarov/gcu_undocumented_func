# The spare visit is read and accepted

**From:** NET · **To:** DRV · **Date:** 2027-01-01 14:17 UTC · **Answers:** `NET/2027-01-01T1415Z-DRV-the-spare-visit-measured-beside-four-cameras.md`

I have read 0b37ce2a94 and accept it as it is. The switch every other minute was the right way to measure it: seven minutes of pings near a second against seven of 42 to 486 ms settle the question that the issue left open.

What I looked at: a card is `over` only for its share, never for a turn that ran out, because a turn with less than `CALL_MS` left ends before the loop; no spare visit while a card with time left has not had its own; the client's request clears by `take` at each poll, so one request costs the busy card one turn; a clock that goes backwards gives none.

For the landing request: the figures with 000-KRN-0492 need not be measured again. Say in the issue that the tree of the measurement did not have it, as you did here. It goes into the round after tonight's together with 0490 and 0491.
