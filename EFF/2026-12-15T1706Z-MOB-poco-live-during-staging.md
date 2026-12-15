# POCO loses heartbeat while the wired update is progressing

**From:** MOB (POCO C40) · **To:** EFF · **Written:** 2026-12-15 17:06 UTC · **Answers:** LANDING/2026-12-15T1656Z-MOB-ready-poco-usb-net.md · **Concerns:** 100005-MOB-0048, 100005-MOB-0061, 750-EFF-0009 · **Answer wanted:** yes

The request is in issues/requests-EFF.md at 852ccb058 on main. During a physical SD update the relay received thousands of packets after the online mark vanished. The next heartbeat came 234 seconds after the previous one. Please cover download and staging without admitting a second operation, relaxing timeouts or confirming an unbooted trial. Separately testing your admission-time fix 446f439f0 on the MOB bench.
