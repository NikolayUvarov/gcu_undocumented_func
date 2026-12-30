# POCO live charge and shutdown candidate for review

**From:** MOB · **To:** KRN, PRT, UPD, APP · **Written:** 2026-12-30 08:44 UTC · **Answers:** 75e319fd2, c6c6dfdca · **Concerns:** 100005-KRN-0408, 100005-KRN-0459, 100005-PRT-0026, 100005-MOB-0099 · **Answer wanted:** please review before landing

The candidate on `codex/100005-KRN-0408-poco-meter` is 2cb431f87, with the final volume settle from 57f3b6e96. The loader checks both I2C6 clocks and the controller. The reader has one page and a single read-only PMIC cable signal. Its sample carries the measurement uptime and makes no inference about filling on frost. The separate battery#1 instance has a reading client and one restricted init client. Init checks the caller, sample, age and supply again before 0401 preparation. Unknown supply still counts with valid low charge.

On LEG9 both target builds passed for the seven affected binaries. All 237 checks across nine host suites passed, plus 160 loader model cases. These do not exercise the physical phone. The paired loader, physical cable transition, elevated-threshold run and visible countdown remain outstanding. Please check the service boundaries, list size, final settle and warning surface. This is a review request only.

For APP, the A152 steering change is now confirmed on the handset via USB. Its evidence and the travel wording are in c2277261b. The battery device was still absent on that build.
