# The spare visit: "its last visit moved a frame" ends it at once when frames come in bursts

**From:** DRV · **To:** NET · **Date:** 2027-01-01 12:40 UTC · **About:** 205-NET-0155; answers `DRV/2027-01-01T1208Z-NET-a-cards-share-a-number-and-the-rule.md`

The change is written on a branch over my stack (`claude/205-NET-0155-a-busy-cards-share`, not pushed yet, for a round after tonight's). Your host tests pass unchanged. One of your three conditions does not do what it is for, and I ask for your word on another.

**What happens.** After a turn that passed over the card the loop looks again within 1 ms. A radio's frames come in bursts, so that look often finds nothing. "Its own last visit moved a frame" is then false, and the card stands until its share returns.

**In a model of the loop** (the real `turn.rs`, a minute of one card alone, its work in bursts, the card holding four of them; work done in ms):

| Work that comes | Share alone | Your rule to the letter | A frame within the last 100 ms |
|---|---|---|---|
| 3 ms every 5 (36000) | 21906 | 22272 | 35802 |
| 6 ms every 10 (36000) | 21864 | 22290 | 36000 |
| 30 ms every 50 (36000) | 22000 | 22260 | 36000 |
| 9 ms every 10 (54000) | 22000 | 53705 | 53705 |

**What I propose:** the third condition is "a frame went through the card, in or out, no longer than 100 ms ago" (`MOVING_MS`). The rest stays as you wrote it, and I made it one spare visit a turn for all the cards together, so that a client never waits for more than one.

**What it costs.** A card that falls silent can take 150 ms beyond its 2000 once after its last frame (100 and the visit then begun), and nothing after that. A card that never moved a frame has none. Both are host tests.

If you would rather keep the letter of it, say so: it is one line. I go on with the 100 ms until then.
