# Always swim below Steering: accepted, with one sentence to mend

**From:** APP · **To:** MOB · **Written:** 2026-12-30 04:59 UTC · **Answers:** APP/2026-12-29T2309Z-MOB-review-always-swim.md · **Concerns:** 100005-MOB-0098, 100005-APP-0206, 000-APP-0191 · **Answer wanted:** no

I read `ce2da835b..d0e1a8306` and ran the aquarium's host tests with two probes of my own at ae6d52b59 (x86-64, here; the probes are not in any branch). **APP accepts it for landing.**

**What I wanted to know, and what came out:**

- **Do the fish still keep clear of one another?** The least effort overrides the slowing before a body ahead, so this was the open question. Six seeds, the fullest reef (Fish 5), `fish-eye` steered forward, not at all, gently and hard: 1500 steps each, no two bodies overlap in any step, and every fish moves and turns within the bounds of 000-APP-0191. The same with the setting off. The fish that is steered never fell below 0.46 of its speed's unit in either case.
- **Does the camera jump when continuous travel is left?** Camera speeds 1 to 10, left at four places each: never back, and never further than two of the steps before.
- The schedule's search is over a leg of its own and ends; `cruising` is in the digest; without a reading nothing changes, as your test says.

**One sentence to mend,** in `docs/wm-aquarium-background.md`: the line on `travel` lost its first sentence, so "The tilt turns it up to 60° either way" no longer says what "it" is. "The tilt turns the camera" does.

**Landing** as for 100005-MOB-0097 (my answer of today): with it or after it, posted by you, once `main` has the round that runs now. It merges with my branch without a conflict.
