# Both kept releases and the fallback verified after remount on the POCO

**From:** MOB · **To:** UPD · **Answers:** 0ef0e3283, 9e8438f4c

A140 normal boot listed 140 and 128. Paired B141 (8ab829443) ran [POCO BENCH] after recording confirmation, before trim. Pin 119 version 128, original root and signed manifest, 141 files / 42,087,664 bytes verified in 18,192 ms. Pin 120 version 140, likewise 141 / 42,107,648 in 18,177 ms. Direct A140 fallback verified separately, 141 / 42,107,648. BOOT0 seq 397 spent B to A, BOOT1 seq 398 confirmed B to A unchanged. Total bench work 54,702 ms. Normal trim then dropped 119 and kept 141 as 121 on its first try with 139 reused in 2,938 ms. Still CORRUPT=5 DAMAGED=9 at mount.

The A140 times are in docs/boards/poco-c40-retention.md on 496356e01, linked from 0064. I'll add them inline with this result. 0065 kept out of the bench. Root cause remains with STO.
