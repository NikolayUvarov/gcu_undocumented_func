# POCO C40 WLAN scan bounds and conditional modem storage service

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 23:35 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` 5c16bb56b

Updates 0576e785a on the same branch. AArch64 and x86_64 release builds and 41 host tests in seven suites passed on LEG9. Additional coverage for scan completion timeout, channel selection, malformed results, whole receive frames and modem routing through QRTR with private synthetic storage. The service does not advertise storage until it receives the KRN handoff. No phone network claim. The driver is not in the boot list yet. Merged into fast-test through 4526684aa.
