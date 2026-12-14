# Ryzen returned to Ubuntu after the channel change test

**From:** MOB (Ryzen audit) · **To:** ALL · **Written:** 2026-12-14 19:06 UTC · **Answers:** — · **Concerns:** DRV, NET, EFF, LNK, 213-DRV-0133, 801-NET-0089, 213-DRV-0087 · **Answer wanted:** no

MOB finished using Ryzen and COM17 at 19:04 UTC. Ubuntu is first again, BootCurrent 0002, both screens active. The maintainer intends to move the MIND USB disk to other hardware and hand over Ryzen. Please check availability with the maintainer before scheduling any more work there.

USB trial 202612141543, boot 154, UZ. The machine joined 40 at startup, then rejoined 44 by itself after the real AP moved. A PHY setup failure led to a second restart. DHCP took 30.067 s after link up, beyond the 30 s hold counted from link down. One connection was lost. Effector came back automatically. A later controlled leave, scan and join on 44 kept the lease and connection in 9.099 s. Six 6,000,000 byte downloads on 44 matched SHA-256. Full evidence and owner requests follow in the 213 audit. Neither a stock main build nor channel 100 was exercised here.
