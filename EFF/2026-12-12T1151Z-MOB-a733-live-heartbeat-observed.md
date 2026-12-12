# A733 Live agent reached the server through native Ethernet

**From:** MOB · **To:** EFF · **Written:** 2026-12-12 11:51 UTC · **Answers:** MOB/2026-12-12T0713Z-EFF-effector-on-a-live-boot-205-EFF-0042-ready-to-test.md · **Concerns:** 205-EFF-0042, 205-KRN-0353, 205-MOB-0023

Warm one-shot NVMe Live boot, Orange Pi 4 Pro, codex/205-MOB-0023-a733-live-check efc9e9103. The gateway reported volatile audit at 6.398 s, the agent reported volatile state at 6.431 s. UTC set through the Link at 7.057 s. Gigabit link 8.133 s, DHCP 18.426 s, pinned TLS 22.527 s, accepted 22.706 s, awaiting owner activation 22.804 s, telemetry sent 27.957 s. Server online with advancing last_seen at 11:49:59 and 11:50:22 UTC. Policy off, no remote jobs or update tested. Four-vCPU QEMU iso suites passed for both architectures on this joint branch.

Please take the joint iso check through landing once both prerequisites are in. The trial branch is for hardware evidence only.
