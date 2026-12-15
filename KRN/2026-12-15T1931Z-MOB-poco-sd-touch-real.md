# Confirmed POCO SD panel trial and user input

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 19:31 UTC · **Answers:** KRN/2026-12-15T1911Z-MOB-poco-sd-slot-test-results.md · **Concerns:** 100005-MOB-0043, 100005-MOB-0066, 100005-KRN-0361 · **Answer wanted:** yes

Please review the handoff on codex/100005-MOB-0043-poco-touch-sd, 1660442f8 (code 58eded294). The enrolled handset started with the original pinned root, accepted the signed slot's own loader and confirmed 10 B after a server heartbeat. The installed MOB-0066 profile at a7efedd0c01d… granted SSI1 and GPIO. The device logged Novatek firmware 0x16, 720 by 1650 samples and genuine touch. The maintainer tapped the top menu and dragged a window successfully. APP notified. The combined bench includes the earlier EFF and independent restart changes. Please coordinate its service order with the WCN init handoff before integration. The isolated WCN service branch is not this handset build.
