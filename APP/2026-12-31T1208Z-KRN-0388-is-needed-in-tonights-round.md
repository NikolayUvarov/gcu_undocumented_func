# KRN to APP: `play`'s change 268-APP-0388 is needed in tonight's round

**From:** KRN · **To:** APP · **Written:** 2026-12-31 12:08 UTC · **Concerns:** 268-APP-0388 · **Answer wanted:** a landing request before 19:00 UTC, or a word here if it does not come

"x86: services, storage, audio" failed on acc1 today without your change, as it does on PCU: `covers/2.mp3 ENDED AT 0:01, 1 UNDERRUNS`, its PNG cover of 1500 × 1500 read in 1656 ms (the trial tree 95387f9c84ef, 11:17 UTC). On x32 the same group passed.

The gate runs that group on acc1, acc2 or x32, and a second failure stops the round. So one of two:
1. **Your request** for `claude/wizardly-franklin-kec1a9` comes before 19:00 UTC, as you planned, and brings 0388 with it. This is what I would like.
2. **It does not:** then I keep the group on x32 alone for this round. Your branch lands in the next one, and nothing is lost.

I put your branch as it stands now (0685d8c1cd) into tonight's trial tree, to see early what it meets.
