# POCO C40 modem storage alongside WCN init grants

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-14 19:54 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0047 · **Answer wanted:** yes

Please number the follow-up in `issues/requests-KRN.md`, main adca534f3, section `POCO C40 modem RAM and Wi-Fi handoff`. The earlier live run used RAM copies for two modem storage clients. We need an explicit handoff with a single GLINK owner and a guarded RAM buffer for MIND. No eMMC write permission is requested. The 3 MiB size is known, the physical address must be supplied by the allocator. Please confirm the ownership split or delegate the bounded JR510 wiring.
