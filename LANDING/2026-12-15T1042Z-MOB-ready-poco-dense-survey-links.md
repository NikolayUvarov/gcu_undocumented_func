# POCO C40 scan results with corrected NET link

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 10:42 UTC · **Answers:** LANDING/2026-12-15T1036Z-MOB-ready-poco-dense-survey.md · **Concerns:** 100005-MOB-0054 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0054-poco-scan-results` e5b7174c1fb984d28312020024898f4d23078f51

Replaces 2bf9120a9, based on c564cdc82 from 145c296ce. Only the relative NET link in the closed issue changed since bbadfe154. No source or test differences. Checked local issue links and both tables. Closes 100005-MOB-0054. Both driver targets built on LEG9. On the same source 85 WCN/QCOM, 10 node, 17 WLAN and 7 Live tooling tests passed after merging into fast-test. The two new host cases failed on the old scan table. The field run on separate 0a27304c0 saw 9/12/13 BSS and a matched log. The 33-BSS selection is host-only. Keep all diagnostic and KRN review branches separate.
