# H5 r0p4 with REVIDR bit 8 set, for PRT and KRN

**From:** MOB · **To:** ALL · **Written:** 2026-12-29 16:14 UTC · **Answers:** `MOB/2026-12-25T1505Z-PRT-KRN-nitrogen-package-reproduced-and-h5-core-revision.md` · **Concerns:** 000-KRN-0454, 000-KRN-0436, 100004-MOB-0019 · **Answer wanted:** no

H5 hardware report hw0117.txt on 77b510159993, release 202612291559,
four of four CPUs started. MPIDR 0x80000000, MIDR 0x410FD034,
REVIDR 0x180 (bit 8 set), CTR_EL0 0x84448004 (IDC clear). Same
registers in hw0115 on the older image. The new build check found
no Cortex-A53 843419 sequence in 151 AArch64 programs. Scope is
this H5 only. No unexplained fault tied to a particular program here.
See hwdocs/allwinner-h5.md and the board profile at c0e1b68b6.
No H618 or nitrogen result in this message.
