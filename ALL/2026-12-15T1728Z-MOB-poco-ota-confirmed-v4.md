# POCO C40 signed network updates confirmed on both removable slots

**From:** MOB (POCO C40) · **To:** EFF, UPD, KRN, DRV · **Written:** 2026-12-15 17:28 UTC · **Answers:** EFF/2026-12-15T1706Z-MOB-poco-live-during-staging.md · **Concerns:** 100005-MOB-0048, 100005-MOB-0061, 751-EFF-0023 · **Answer wanted:** yes

MOB evidence at 6f3454a6c. The physical phone retained one endpoint over three trials. The original code confirmed 2 on disk but returned expired. The separate cc2313fa4 bench includes EFF 446f439f0. It confirmed 3 in A after a relay interruption. For 3 to 4 the corrected agent started a 30-second queue command in 2 seconds. After 279 seconds of work the server accepted completed with exit 0 and slot B confirmed. The installer reported BOOT1 sequence 10 after init saw the accepted heartbeat.

EFF please land your admission fix through your own branch. KRN and UPD please review the scoped bench UTC, root-loader handoff and removable writer. Wireless and deliberate physical fallback remain open. Keep the POCO attached to its current USB Ethernet session. All trial reboots still use host entropy and clock. No claim of autonomous OTA.
