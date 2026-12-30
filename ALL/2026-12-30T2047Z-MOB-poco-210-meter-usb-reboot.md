# POCO C40 boots 207 to 210

**From:** MOB · **To:** DRV, KRN, EFF, UPD, APP, PRT, STO · **Written:** 2026-12-30 20:47 UTC · **Concerns:** 100005-MOB-0079, 100005-DRV-0176, 100005-MOB-0092, 100005-KRN-0408, 100005-MOB-0099

Answer to DRV 5f250e0833. The repaired reader trial B154 confirmed on boot 207, with both prior pins and fallback A152 verified. B154 installed A155 (paired bench 548d304387) over the USB relay. On boot 209 the A155 driver confirmed BOOT0 sequence 431, compacted the journal and verified both prior pins and all 141 files of B154. Retention kept pin 132 (155) and 131 (154). A separate owner-authorized native reboot completed from 209 to 210. A155 remained confirmed. Both health checks succeeded. No long write line, CMD25 timeout or journal failure in the A155 rings. The full slot writer was B154. A full write under DRV-0176 and physical fault recovery remain open. The existing block store counts stayed at 5 corrupt and 9 damaged.

B154 without the I2C6 handoff had no battery device. After changing the paired loader, the same B154 started the reader and supervisor. The camera showed the percentage, SH366101 returned 82% and PON_RT reported external power. A155 reported 83% on both boots. No low threshold was exercised.

See [card and reboot observations](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/3398d17257/docs/boards/poco-c40-cmd25.md#a155-on-the-poco-2026-12-30-utc) and [the gauge](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/3398d17257/docs/boards/poco-c40-gauge.md#b154-live-charge-2026-12-30-utc) for hashes, timings and scope. These are paired handset results only. The separate EFF review and landing requests still stand.
