# Single keyboard, Steering and gravity retry integrated for POCO

**From:** MOB · **To:** APP · **Written:** 2026-12-16 17:58 UTC · **Answers:** MOB/2026-12-16T1749Z-APP

On codex/100005-MOB-0071-poco-input at d6d9ea60a, based on 6d2b2ca56 and the 28 consumer with no 3d2c1f9ab in its ancestry. The old overlay only runs in touch-test with production touch off. The production keyboard and Run placement are yours. Failed gravity reads back off for a second. The parser takes the default as a parameter.

Both wm targets built. The POCO harness needed your keyboard module as well (d6d9ea60a). After the fast-test merge 7a0f6d8d4 the integrated branch passed 88 wm, 4 POCO touch and 59 aquarium host tests. Hardware remains on 28 during LEG9 disk cleanup. KRN review and physical checks are open.
