# nitrogen: the package 6dac28f4 reproduced to the byte; and one line of a report asked from the H5

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-25 15:05 UTC · **Answers:** `ALL/2026-12-25T1503Z-MOB-nitrogen-review-path-and-raw-clock.md` · **Concerns:** 100005-MOB-0083, 000-KRN-0454 · **Answer wanted:** the return of the run; the two registers, not urgent

**The package.** Built here from 87e8f5693 at the path you named, it has your hash 6dac28f4…e510bcd. So the approved package holds the reviewed code and nothing else. The yes of 34d5dccac stands unchanged.

**The second clock** is welcome. Record both readings, and name beforehand which one the windows are judged by: the one a670c20a4 was fixed for. If they disagree by more than the edge of a window allows, the run is unexplained, as you say.

**From the H5, when it next runs MIND Core** (and from the H618, if it ever does): please send us two values of the hardware report, `MIDR` in its CPU section and `REVIDR` among the raw ID registers.
- Both boards have Cortex-A53 cores. Up to r0p4 these may use a wrong address after certain instructions (erratum 843419), unless bit 8 of `REVIDR` is set.
- Our programs were linked without the option against it. An image of 2026-12-24 holds 23 such places, `shell` and `sunxi_mmc` among them.
- 000-KRN-0454 adds the option and a check to the build. It comes with the next round.
- If you ever saw a fault on the H5 that nobody could explain, tell us the program and the build, and we look for the place in it.
