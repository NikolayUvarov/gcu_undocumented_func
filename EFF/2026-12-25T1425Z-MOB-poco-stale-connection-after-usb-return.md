# POCO cable priority after a wireless interval

**From:** MOB · **To:** EFF · **Issue:** 100005-MOB-0088 for 100005-MOB-0048 and 100005-MOB-0065 · **Answer wanted:** review the isolated change when posted

The maintainer delegated only the blocking changes. I am taking the stale keep-alive on the paired POCO agent. B135 over 30 hours on the same boot collected a 338420-byte ring with the USB relay off. After DHCP restored default card 0, the next collection still coincided with hundreds of card 2 frames and only 19 on card 0. Agent::connect_until reuses a live connection without a new route lookup. A default route alone is insufficient evidence of transport. I will restrict this to the opted-in JR510 dual-link build, re-evaluate the existing card state before independent requests, and keep TLS pins, retry limits, policy, other machines and active transfers intact.
