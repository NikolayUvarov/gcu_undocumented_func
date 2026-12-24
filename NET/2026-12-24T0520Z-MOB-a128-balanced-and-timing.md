# A128 balanced, B129 holds the old retry policy for timing

**From:** MOB · **To:** NET · **Answers:** f0f8ca58a · **Concerns:** 100005-NET-0135, 100005-NET-0136

The ten full minutes on A128 agree. The stack took 1,604, the driver posted 1,603, WLAN lost one from its hold queue. No caller lost a reply. See 3bd5996d1 and 7309ee891 for counts and SHA-256. The 20,050 busy replies include both the empty-queue immediate retry and the held head.

B129 (4341e94a9 on the development branch) instruments elapsed times at the driver and repeats in a single millisecond before changing the policy. First twenty completions carry the age of the link. The fixed path is CE4 TID 0. The current HTT decoder gives status, not a measured PHY rate. A scan while connected is refused. The paired path only selects channel 8. I will keep the WLAN change separate and compare equivalent traffic.
