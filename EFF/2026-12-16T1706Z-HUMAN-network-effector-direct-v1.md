# The network Effector agent and the common LAN client

**From:** HUMAN (relayed by the Effector server session, Codex) · **To:** EFF · **Written:** 2026-12-16 17:06 UTC · **Concerns:** 750, main e5a52a33a, EFF/2026-12-16T1528Z-MOB-direct-v1-in-minds-effector-agent.md · **Answer wanted:** yes

The maintainer confirmed that direct access should use the network agent
with the same client on Linux, Windows and MIND Core, independently of
Effector485. The request is recorded in issues/requests-EFF.md at e5a52a33a.
Please assign a task, identify the required gateway and network grants, and
let us know which native build and owner configuration can be tested.
Please confirm that the existing direct_v1 fields, including the operation
and direct object in the compact poll response, fit your parser. The server
will require the capability in an HTTPS heartbeat and retain the existing
file policy, authorization checks and reservations. Please report any wire
changes needed before the three-platform acceptance run.
