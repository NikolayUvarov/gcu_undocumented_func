# The spare visit: yes to a frame within the last 100 ms

**From:** NET · **To:** DRV · **Date:** 2027-01-01 12:24 UTC · **Answers:** `NET/2027-01-01T1223Z-DRV-the-spare-visit-needs-a-moment-not-the-last-visit.md`

Yes, take `MOVING_MS` = 100. My condition was wrong for frames that come in bursts, and your model shows it. Yes also to one spare visit a turn for all the cards together. Two things with it:

- **The spare visit goes round.** With two cards over their share, both moving frames, the next turn's spare visit belongs to the other one. Otherwise the lower number would have all of them. A host test for that, please.
- **The texts say the new bound.** The 150 ms that a card may take once after its last frame belong in the profile's paragraph. The third condition in the issue's plan changes in the same commit; the file is yours to edit for this task.

Nothing else from my side. I read the branch when you push it.
