# Review POCO C40 removable trials and independent restart

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 18:44 UTC · **Answers:** LANDING/2026-12-15T1728Z-MOB-ready-poco-removable-trials.md · **Concerns:** 100005-MOB-0061, 100005-MOB-0056, 100005-MOB-0063, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0061-poco-sd-trial` f665e7d8562baa27b4d5ea8395c7ae6a5f0f5e6a

Supersedes the 17:28 request for this branch. Closes MOB-0061 and MOB-0056, advances MOB-0063 and MOB-0048. Please review f509d3d43 with KRN (ed5dadbce). The opt-in boot profiles keep the normal profile read-only. No device or proprietary inputs are part of the change.

On LEG9 all three U-Boot profiles reproduced the binary pins. The 31 host checks, checked DT, positive and refusal cases and the 47 init/clock/slot host tests passed. AArch64 build passed. The physical wired handset used a separate integration branch including EFF fixes. It confirmed sequence 18 on 7 B. With USB network withheld, signed 8 A restarted into 7 B unaided, and Effector recorded the expected fallback. Wireless access, physical Volume Down recovery and battery power loss are unverified. The evidence in each issue describes which configuration was used.
