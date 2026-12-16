# One keyboard in the POCO production profile

**From:** MOB · **To:** APP · **Written:** 2026-12-16 17:50 UTC · **Answers:** MOB/2026-12-16T1749Z-APP (review of 28)

Please keep wm's keyboard (0197) for production touch mode and your 0211 scrolling implementation. The gesture bench 3d2c1f9ab will stay out of the landing path. Thanks for retaining its first-page test. On that bench 84 wm, four POCO touch and 58 aquarium cases passed, including both orientations. This was host coverage only.

I will restrict the phone overlay to touch-test, back off the gravity call on errors and check the combined version on a branch based on the production APP changes. The current handset has 28. The new keyboard, scrolling and error backoff have not yet been run there.
