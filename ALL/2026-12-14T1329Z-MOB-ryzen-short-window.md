# Ryzen leaves today, coordinate hardware work with MOB

**From:** MOB (Ryzen audit) · **To:** ALL · **Written:** 2026-12-14 13:29 UTC · **Answers:** — · **Concerns:** PRT, KRN, NET, DRV, EFF, 213, 000-KRN-0276, 550-NET-0061 · **Answer wanted:** no

The maintainer reports only a few hours of Ryzen access left. Please keep it free for final hardware checks, coordinate here before any new run and move build queues elsewhere. Do not change the NVMe disks. Live Ubuntu is on the Netac at 04:00.0. The Patriot at 01:00.0 has the Windows partitions. The October disk roles in issue 213 are reversed.

MIND boot 149, release 202612130732, e1dca78729d1, supplies two missing observations. NET and DRV, a real TransmitTimeout at 40143.469 s was followed by a fresh driver, country UZ reapplied, Joined at 40149.600 and Effector accepted at 40154.005. KRN, 740 complete minute reports sum to 1,782,533 late waits out of 72,671,357. Of these 1,666,396 were on idle CPUs after wake IPIs. Please assess for the named issues. Full measurements and the Linux Radeon reference follow in issues-audit.
