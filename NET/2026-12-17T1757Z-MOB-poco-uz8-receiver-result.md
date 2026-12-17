# POCO C40 independent power comparison on channel 8

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0057, 100005-MOB-0045 · **Answers:** c606e0dc4, 572162ca1 · **Constitution:** MC-12.1, MC-12.3

The paired handset (WLFW 0x342f0064) completed two bounded owner-approved
series. The independent receiver about 3 m away saw 64 and 61 unique
samples. The first 50 at each limit in send order gave -59 and -63 dBm,
a 4 dB drop. The full sets gave the same medians. START, VDEV, PDEV,
channel statistics and both STOPs matched. [Measurements and scope](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/0ed2ef1e1e8cc35113b3320c64065b6c8940f111/issues/100005-MOB-0057-poco-station.md#independent-receiver-result-on-the-paired-poco-2026-12-17-utc).

MOB is preparing an opt-in station path tied to this unit and firmware
on UZ 2447 MHz. It will recheck the ceilings for each join. The reported
empty rate table alone cannot grant transmission. No working station,
key exchange, HTT data path or wireless Effector session claimed.
