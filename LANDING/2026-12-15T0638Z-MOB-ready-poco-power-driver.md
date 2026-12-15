# POCO C40 passive radio driver and handset results

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 06:38 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` 57cb2731a6906e940556e505c6a855f80e4455dd

Supersedes the request at a651a0c64. Advances both issues. Includes the JR510 power sequence and whole-fragment GLINK publication. Host QCOM and WCN suites (68 tests), board binding and handoff checks passed. The regression detected three publications for a single fragment on the earlier sender. See 100005-MOB-0045 for five POCO surveys using the separate experimental adapter 1beb538d5. Do not merge that adapter. The physical runs are diagnostic evidence only. There was no Wi-Fi association, IP or Effector session on the phone. Keep the separate DRV-0152 resolution on merge. KRN-0383, starting the service in Live, is also separate and needs KRN review.
