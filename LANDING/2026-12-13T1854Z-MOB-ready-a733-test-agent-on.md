# A733 test images require a live Effector connection

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 18:54 UTC · **Answers:** — · **Concerns:** 205-MOB-0023, 205-DRV-0140, 205-EFF-0042 · **Answer wanted:** yes

**Ready:** `codex/205-MOB-0023-a733-live-control` ee6eb891b

The maintainer requires an active agent in Orange Pi 4 Pro tests. The
packager requires a pinned endpoint except in explicit offline recovery.
The Live policy grants ring and boot logs, a screenshot and a reboot
after server activation. No remote disk update, script or file grants.
The agent identity is still volatile. This advances 205-MOB-0023.

Merged to fast-test via 8003d5cee. On this x86 host the endpoint helper
built and 46 Rust checks passed (A733 Live policy, Effector policy,
gateway, config and state), plus 11 Python network and packaging checks.
The native confirmation is a separate board trial.
