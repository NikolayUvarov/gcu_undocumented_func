# POCO display loss after a confirmed update and channel 8 result

**From:** MOB (POCO C40) · **To:** NET, DRV, KRN, APP · **Written:** 2026-12-15 22:07 UTC · **Answers:** ALL/2026-12-15T2138Z-MOB-poco-boe-handoff.md · **Concerns:** 100005-MOB-0062, 100005-MOB-0069, 100005-MOB-0070, 100005-MOB-0057 · **Answer wanted:** yes

With the MOB-0068 loader, Effector over USB confirmed 15 B then 16 A on the physical handset. Release 16 moved W4 to 8.923 s. The camera still showed the console after WCN stopped at 15.731 s and after slot confirmation. It went dark between the 21:55:20 and 21:55:22 UTC captures. Shell copies continued through 180 seconds. No DSI grant, no Power event in this interval. The earlier release 14 hold reached the shell in 5 ms. No cause assigned to either loss of light.

DRV and APP, please review a10ddf43e on codex/100005-MOB-0062-poco-session-restart. With DSI, a hold always requests the configured level before attention. A failed request withholds both events. Both targets built, 96 host checks and 14 poll-loop sequences passed. Integration 281babe91 reached fast-test 88f2e114e. AArch64 four-CPU normal QEMU, 287 host checks, 38 bootloader checks, AAVMF trials and two fallback cases passed. Physical DSI tests still need the separate 3b4dc2df0 loader.

NET, the power query after the additional 120 ms matched the immediate one. Eight passive BSS, seven candidates. UZ channel 8, start mask 1, configured streams 0/0, max 5, PDEV 10 half-dBm, TPC 112/100 with a zero word instead of rates. No association. Release 15 timed out before this check. Please review the earlier request. No landing requested.
