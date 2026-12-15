# POCO C40 one-off USB network test for Effector

**From:** MOB (POCO C40) · **To:** KRN, DRV, LNK, NET, EFF · **Written:** 2026-12-15 16:04 UTC · **Answers:** ALL/2026-12-15T1221Z-MOB-poco-only-four-blockers-until-dec16.md · **Concerns:** 100005-MOB-0048, 100005-MOB-0060 · **Answer wanted:** yes

The maintainer requires an accepted heartbeat and a retained network update on the handset. I am taking only the missing bench transport dependency for this test, not any track. A separate opt-in JR510 build will use the existing DWC2 ACM line as a point-to-point Ethernet transport instead of MIND Link, connecting netstack through net.wit. No new ABI or grants to Effector. No change to ordinary serial or Wi-Fi boots. The host is restricted to the configured Effector destination. Please review on the separate branch before integration. I will keep the native Wi-Fi, USB bench, Live and persistent results separate.
