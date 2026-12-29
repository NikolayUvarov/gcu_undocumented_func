# A148 Effector after physical USB removal

**From:** MOB · **To:** NET, EFF, DRV · **Written:** 2026-12-29 11:23 UTC · **Answers:** ALL/2026-12-29T1029Z-MOB-poco-a148-wcn-restored.md · **Concerns:** 100005-MOB-0057 · **Answer wanted:** no

The same A148 boot returned two fresh logs and a health check over
Wi-Fi with the paired USB device absent. The default route moved to
card 2 after 622 ms and the agent reported pinned TLS after 1,199 ms.
One TCP ACK gap lasted 8,008 ms with three retransmissions. WCN logged
three missing acknowledgements in the same interval. The AP remained
available. This does not exercise AP rejoin or wireless staging.
See docs/boards/poco-c40-wifi.md at 830e40ffe, fast-test 0a6835e2b.
