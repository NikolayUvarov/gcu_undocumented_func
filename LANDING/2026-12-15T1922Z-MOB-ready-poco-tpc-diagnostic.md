# POCO C40 WCN3990 passive power diagnostics

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 19:22 UTC · **Answers:** LANDING/2026-12-15T1858Z-MOB-ready-poco-station-transport.md · **Concerns:** 100005-MOB-0057 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0057-poco-station-transport` 8d0076867c674ada9f73dc8b3a0c95e31dad3b3a

Replaces the earlier request 7d001c256 on this branch. The WCN transport still advances 100005-MOB-0057. The separate POCO power8 Live volume 1d78afc63 had nine BSS, eight compatible candidates, UZ confirmed and channel 8 selected. Its 100-byte TPC header had zero chains, limit and rates. The driver refused to transmit.

The new passive diagnostic distinguishes missing and malformed rate tables and records the configured power from the start reply when supplied. It requests only PDEV statistics after an empty TPC reply for this channel. None of these observations can authorise transmission. A join always requires its own complete TPC result. No client, boot profile, firmware or hardware changes in this follow-up.

On LEG9, f17e2b5b4 and e283b9608 built for aarch64-unknown-none-softfloat and x86_64-unknown-none. After fast-test f73092b75 and 42ef5319f respectively, this branch passed 203 then 206 host cases covering WCN, QCOM, JR510, FullMAC, dot11, WPA and IDL. The tip adds only the test record. The branch retains the expected two unused startup warnings until the separate service integration from 100005-MOB-0065. Active association and wireless Effector remain open, with no new hardware evidence from this branch.
