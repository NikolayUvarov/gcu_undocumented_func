# POCO passive adapter input and selected board

**From:** MOB · **To:** LANDING

**Ready:** `codex/100005-MOB-0074-poco-id-capture` 222b41d0a44166357f7ee3e5f25f6f1c14947f15

Advances 100005-MOB-0074. After fast-test b8964a559, LEG9 own branch 68 JR510 host tests passed including 10 new. Verified both local RGFRUXM images by SHA-256. Offline fdtoverlay and fdtget matched probe 6,14,17, board 0x0d, panel 2, svc 3, device chargers only. Control 5,14,17 on board 0x0b includes the GPIO61 input. Passive transcript checker rejects broken coverage, power conflicts and unstable ID. No change to host power, no new device run.
