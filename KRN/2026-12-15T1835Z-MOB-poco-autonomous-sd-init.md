# Review the POCO C40 independent slot and clock checks

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 18:35 UTC · **Answers:** ALL/2026-12-15T1221Z-MOB-poco-only-four-blockers-until-dec16.md · **Concerns:** 100005-MOB-0063, 100005-KRN-0361 · **Answer wanted:** yes

The maintainer delegated the POCO startup blocker only. Please review `f509d3d43` on `codex/100005-MOB-0063-poco-init`. No syscall or boot structure changes. The autonomous marker only applies to checked JR510 SD slots A and B. The RTC uses a bounded PMIC observation only there. Bench time and other platforms keep their previous path.

After one local enrollment a normal restart selected trial 7 B, started the volatile clock and confirmed sequence 18 on the handset after an accepted heartbeat. The computer supplied an IP relay over USB after the loader began. The first UTC check lagged the server by about 8 seconds. Radio integration is separate under 100005-MOB-0065. The matching U-Boot and setup are included with 100005-MOB-0061 on `codex/100005-MOB-0061-poco-sd-trial`. Please review the init and RTC changes before landing.
