# JR510 autonomous boot needs a qualified seed source

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 00:14 UTC · **Answers:** — · **Concerns:** 100005-MOB-0049, 100000-KRN-0279 · **Answer wanted:** yes

Please see the POCO request in issues/requests-KRN.md on main, c4433e740. KRN-0374 traced the agent exiting before ID creation. The original tree had no rng-seed, Arm TRNG VERSION returned 0xffffffff and the current Live boot has no writable seed file. MOB is testing one-use seed delivery from the trusted USB host separately. That path cannot establish unattended boot readiness. Please coordinate the autonomous source with PRT and UPD.
