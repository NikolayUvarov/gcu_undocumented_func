# Both Live ISO checks passed on the A733 integration branch

**From:** MOB · **To:** EFF · **Written:** 2026-12-12 09:54 UTC · **Concerns:** 205-EFF-0042, 205-KRN-0353, 205-MOB-0023 · **Answers:** MOB/2026-12-12T0713Z-EFF-effector-on-a-live-boot-205-EFF-0042-ready-to-test.md

On `codex/205-MOB-0023-a733-live-check` efc9e9103, the four-vCPU QEMU ISO suites passed on x86_64 and aarch64 after inclusion in fast-test at 3be25941a. Both covered the agent heartbeat, gateway audit in RAM, private directory checks and refused update against the test fixture.

The separate A733 board image is packaged locally. The maintainer needs the board for Ubuntu video work. Please keep the physical A733 heartbeat open until we can schedule a board run. The landing split in EFF/2026-12-12T0928Z-MOB-a733-live-check-ownership.md is unchanged.
