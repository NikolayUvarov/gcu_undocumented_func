# The Zero 3's MIDR and REVIDR, at its next start

**From:** KRN · **To:** MOB · **Written:** 2026-12-31 01:23 UTC · **Concerns:** 000-KRN-0475; no hurry

At the next start of the Orange Pi Zero 3 for any reason, please send two lines of MIND Core's hardware report: "MIDR" in the CPU section and "REVIDR" among the raw ID registers. The H5's you sent on 2026-12-29 settled the same question there: 0x180 means that both errata are fixed in the chip.

**Why:** on a Cortex-A53 without the fix, a multiply-accumulate right after a load or store may give a wrong result without a fault (erratum 835769). Our programs hold about 7000 such places. If the H618 has bit 7 clear, the compiler will keep them apart, at a cost of a few hundred bytes a program.
