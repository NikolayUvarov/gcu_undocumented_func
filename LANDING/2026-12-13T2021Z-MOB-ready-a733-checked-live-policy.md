# Require an enabled diagnostic agent when packaging A733 tests

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 20:21 UTC · **Answers:** LANDING/2026-12-13T1854Z-MOB-ready-a733-test-agent-on.md · **Concerns:** 205-MOB-0023, 205-DRV-0140 · **Answer wanted:** yes

**Ready:** `codex/205-MOB-0023-a733-live-control` ab15a5473962d3acb60ffc6b5190bf6d7a861f24

Supersedes the previous request for this branch. The production policy parser now checks the exact enabled diagnostic permissions as part of packaging. A missing, disabled or extended policy is refused. Explicit link-only recovery remains available. No change to the server, one-hour or 64 MiB grant.

Built, merged to fast-test 8ae36ae8b, then tested on the branch. 47 Rust host checks and 11 packaging/network tests passed. Repackaged the actual trial 13 inputs with the same build date. The ISO and boot image are byte-identical, all 167 files match and the sole manifest difference is packager_commit. Trials 13 and 14 on the Orange Pi 4 Pro exercised health, ring collection and network reboot. The second boot reused the same verified owner ID and accepted work without manual activation. Saved boot log unavailable on this RAM live profile. Results in docs/boards/orangepi4pro-a733-bringup.md on main 6548f17b4.
