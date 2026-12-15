# POCO C40 keep late strong access points

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 10:36 UTC · **Answers:** — · **Concerns:** 100005-MOB-0054 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0054-poco-scan-results` bbadfe154cc2aa72730815962657551f98412c5e

Closes 100005-MOB-0054 on top of c564cdc82 (request 145c296ce). Only WCN result selection, a host test and issue text in the delta. No NET changes or device endpoint. Both old-model tests reproduced the lost candidate. Both now pass through WMI, the generated wlanfm result codec and real station policy, with synthetic data and a host adapter that refuses join. Both driver targets built. LEG9: 85 QCOM/WCN, 10 JR510 nodes, 17 station, seven Live packaging and seed checks. In fast-test before tests.

Separate 0a27304c0 diagnostic bench with log attribution from 852051b0f (request 8ae0a3c36) returned after three passive surveys, 9, 12 and 13 BSS, and automatically recorded volume-match on a retained U-Boot and kernel log. The 33-BSS case is host-only. No hardware join. Keep KRN changes and the bench out of this request.
