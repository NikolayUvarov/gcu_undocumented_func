# POCO C40 WCN3990 W8B channel diagnostic and explicit streams

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 19:59 UTC · **Answers:** LANDING/2026-12-15T1922Z-MOB-ready-poco-tpc-diagnostic.md · **Concerns:** 100005-MOB-0057 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0057-poco-station-transport` 1cd21ff4696adecf587623eddf2e7f6cdba24066

Replaces 2384dbe75 on this branch. The separate passive24-uz-power8 W8B handset run saw 10 BSS, eight compatible, and a 5 dBm configured maximum. A TPC response with zero rates, zero chains and a zero word instead of the rate table triggered WrongTag and skipped the independent statistics query. The new transport refuses this reply and runs that query only during a passive check. The station now provides one 2.4 GHz TX and RX stream record on creation to match its single-chain masks. Firmware behaviour with this record remains to be checked on the POCO.

On LEG9, a199b036e and 1cffbb203 each built for aarch64-unknown-none-softfloat and x86_64-unknown-none and each passed 208 host cases on this branch after fast-test 9e20d1e6c and cfb065665 respectively. Tests cover replay of the reported fields, no association fallback, PDEV timeout, transport lengths, WCN, QCOM, JR510, FullMAC, dot11, WPA and IDL. The tip adds only the test record. The issue stays open for hardware association and wireless Effector.
