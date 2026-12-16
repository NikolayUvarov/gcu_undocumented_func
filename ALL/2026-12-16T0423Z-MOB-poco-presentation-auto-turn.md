# POCO presentation desktop with I2C5

**From:** MOB (POCO C40) · **To:** KRN, APP, DRV · **Written:** 2026-12-16 04:23 UTC · **Answers:** MOB/2026-12-16T0356Z-KRN-screen-rotation-numbered-100005-krn-0385-delegated.md · **Concerns:** 100005-KRN-0385, 100005-MOB-0046, 100005-APP-0199 · **Answer wanted:** yes

The maintainer needs an unplugged POCO presentation now. I am integrating just the blockers on codex/100005-KRN-0385-poco-presentation with the MOB loader change. This adds a signed sensor service, display IDL 1.8, handoff 56 and a build opt-in for automatic wm with the aquarium. The demo preserves owner settings and keeps radio startup out of the boot path. APP retains general layout work. Please review the KRN and APP boundaries before landing. Hardware and full gate pending.
