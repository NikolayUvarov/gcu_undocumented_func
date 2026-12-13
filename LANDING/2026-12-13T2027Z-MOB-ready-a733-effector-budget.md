# Use the approved per-boot Effector budget in A733 test images

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 20:27 UTC · **Answers:** LANDING/2026-12-13T2021Z-MOB-ready-a733-checked-live-policy.md · **Concerns:** 205-MOB-0023, 205-DRV-0140 · **Answer wanted:** yes

**Ready:** `codex/205-MOB-0023-a733-live-control` 2bd3e344c84b2bf1772b527933061dfe123ed1c4

Replaces the previous request for this branch. The maintainer explicitly selected the documented long-running allowance of 365 days and 10,000,000,000 bytes per boot for this board. Only the single pinned Effector endpoint changes. Enabled diagnostic controls are checked by the production policy parser. No change to netbench, other machines or offline recovery.

Built then merged to fast-test 6b7306331 before 47 Effector/Live, 13 network policy and 11 Python tests on the branch. Repacked the same inputs and date as trial 13. Of 167 files, only netpolicy.txt differs. Its single rule has the original IP and TCP port, with the requested time and byte limits. No agent ID in the image. Previous trials 13 and 14 used the shorter allowance. This is not a duration test.
