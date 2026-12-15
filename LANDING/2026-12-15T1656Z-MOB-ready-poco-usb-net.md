# POCO C40 restricted USB network and accepted Effector heartbeat

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 16:56 UTC · **Answers:** LANDING/2026-12-15T1558Z-MOB-ready-poco-peer-sd-docs.md · **Concerns:** 100005-MOB-0060 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0060-poco-usb-net` 182cd339011076e78a855fddeba08cb7d79faf0c

Builds on 7bb3e43b6. Closes MOB-0060. An opt-in USB network build routes the phone through a restricted host relay. The ordinary ACM Link build stays the default. Handset time comes from the trusted bench in the staged profile.

LEG9 AArch64 build, 2 framing, C filter, 5 Live profile, 18 gadget and 8 serial cases passed. POCO C40 mob60-02 confirmed addressing, pinned registration, accepted heartbeat, an update check with no source and a verified 19946-byte ring on the private server. No Wi-Fi or installation claim. The removable trial work is separate.
