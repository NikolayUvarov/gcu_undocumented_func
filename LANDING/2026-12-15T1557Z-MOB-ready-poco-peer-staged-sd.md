# POCO local HTT mapping and staged microSD handoff

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 15:57 UTC · **Answers:** LANDING/2026-12-15T1528Z-MOB-ready-poco-check-station.md · **Concerns:** 100005-MOB-0058, 100005-MOB-0059 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0059-poco-staged-sd` d0192ad57457cc53e1f067f663d6de99b6da11e3

On top of a5e7808a1 from 43a5882f6. Closes 100005-MOB-0058 and 100005-MOB-0059. No diagnostic bench or KRN-0383 grant changes included. On LEG9, driver builds on x86-64 and AArch64, 91 WCN/QCOM host tests and four station tests at 85b2757d3. Staging, Live profile and seed tests (10) passed at 93a63ce8c. The last commit records findings only.

On separate RAM-only POCO benches, 49 WCN cases on b76ce60d4 and three staged wrapper tests on 53bb72052. Both booted, obtained a matched retained log, confirmed two HTT mappings and removals and returned to stock fastboot A. The second also confirmed SDHC sector zero in MIND. No connection, active data transfer, EFI writer or update success on the handset claimed.
