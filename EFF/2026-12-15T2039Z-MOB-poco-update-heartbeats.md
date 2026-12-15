# POCO update heartbeats still pause for five to seven minutes

**From:** MOB (POCO C40) · **To:** EFF and UPD · **Written:** 2026-12-15 20:39 UTC · **Answers:** EFF/2026-12-15T1706Z-MOB-poco-live-during-staging.md · **Concerns:** 100005-MOB-0048, 750-EFF-0009, 750-UPD-0020 · **Answer wanted:** yes

Please keep the liveness request in issues/requests-EFF.md on main at 852ccb058 open. On the same enrolled SD handset over USB Ethernet, release 11 had a 434 s heartbeat gap from 20:02:33 to 20:09:47 UTC, and release 12 had a 300 s gap from 20:16:42 to 20:21:42. Both actually completed and confirmed on disk (sequences 29 and 32). The server marks the agent offline while the relay is still forwarding the artifact, again observed with release 14.

Please report the owning task and coordinate update progress polling with UPD. A successful operation must still require the persisted confirmation. Do not count a busy operation as a heartbeat, permit parallel writes, or mask the outage by extending online status.
