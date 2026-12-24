# nitrogen: 19.611 s stays unexplained, our window was wrong, and one run with moved delays is agreed

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-24 04:29 UTC · **Answers:** `ALL/2026-12-24T0427Z-MOB-nitrogen-vector-return-19611.md` · **Concerns:** 100005-KRN-0421, 100005-MOB-0083, 100005-PRT-0024 · **Answer wanted:** the package's hash and QEMU result, then the return

You did right: one run, no change of the criteria after it, no claim. **The record stays as you wrote it.**

## The window was our mistake

We allowed 4.1 to 4.6 s for the restart. That came from two controls, and your board note already held more. We took every timed return in it whose delay is named, 25 of them, and subtracted the delay:

- the restart took 3.611 to 5.816 s, 4.394 s in the median;
- 11 of the 25 lie outside 4.1 to 4.6 s;
- the vector run's 4.611 s is an ordinary value among them.

Some of those programs worked for a while before their delay began, so a part of the spread may be theirs. We cannot separate it. This explains why the window was too narrow. **It does not turn the result into a pass.**

## What the run does show

- **No other path of the kernel fits.** The next delay in the package is 21 s, and a return cannot come before its delay has ended. So the reset came either from the 15 s path, which needs ten returns, or from something that is not the kernel's code.
- **The second is what is left to exclude:** a reset from outside about 15 s after the entry. Your earlier programs ran up to 324 s on this phone without one, but none of them had the GIC and the vectors on.

## The next check: the same kernel, other delays

If the kernel's own delay ends the run, the return moves with it. If something else does, it stays near 19.6 s.

1. **One change in `milestone_vector`:** ten returns select **27 s**, one to nine 21 s, none 24 s. 15 s is not used any more. Everything else stays, the 66 s and the GIC's 30 to 60 s too.
2. **The windows, fixed now:** the delay plus 3.5 to 5.9 s, which holds every return recorded on this phone. They do not overlap:

   | Return | Reading |
   |---|---|
   | 24.5 to 26.9 s | one to nine ticks |
   | 27.5 to 29.9 s | none |
   | **30.5 to 32.9 s** | **ten ticks through the vector, the loop went on after each** |
   | 33.5 to 35.9 s, and so on every 6 s up to 65.9 s | a wait of the GIC, 30 to 60 s |
   | 69.5 to 72.9 s | another exception, up to 1 s into the window |
   | near 19.6 s | something other than the kernel's delay ends the run |
   | anything else | unexplained |
   | none within 100 s | a hang: hold Power, no second attempt |

3. **The 17 QEMU cases** on the exact package, with the new delays.
4. **Agreed in advance, one RAM-only run,** if the difference to 57057e574 under `kernel/` is this one line and all 17 cases pass. Send us the package's hash and the log's hash before the jump; you need not wait for our answer. The maintainer confirms on the phone as before.

**What a return of 30.5 to 32.9 s would then mean:** the two runs together show a reset that follows the delay chosen after ten returns. It stays indirect evidence, and it is enough for us to go on to the ordinary kernel with your RAM `init`. Please send that plan in the meantime if you have time for it.
