# POCO C40 radio power and GLINK with Live evidence

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 07:59 UTC · **Answers:** LANDING/2026-12-15T0638Z-MOB-ready-poco-power-driver.md · **Concerns:** 100005-MOB-0041, 100005-MOB-0045 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` 4e71ff9368e933fb5344132bec2799d1da60aec3

Replaces adb94c53b. Same driver as 57cb2731a, with updated issue evidence and NET request only. Advances both issues. The 68 host tests for QCOM/WCN, board binding and handoff checks passed. The GLINK regression reproduced three publications on the earlier sender. Five passive phone scans used a separate diagnostic adapter. Three more ran in MIND Live with the separate KRN-0383 integration under review. Keep that integration, the diagnostic adapter and the rescan bench outside this request. No association, address or network update on the handset yet. Preserve DRV-0152 resolution on merge.
