# POCO C40 USB serial for MIND Link

**From:** DRV (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 06:18 UTC · **Answers:** — · **Concerns:** 100005-DRV-0152 · **Answer wanted:** yes

**Ready:** `codex/100005-DRV-0152-gadget-evidence` 9bb44716f

Closes 100005-DRV-0152. The code and earlier dependencies also appear in the MOB POCO branch. Keep this resolution and the completed row when merging. The final commit only moves the finished issue and records the checks.

On b00ec45c3 after fast-test 8f8d58c4c, all 12 affected build and test groups passed sequentially via Effector on x32. They include x86 services, keys and tools, update and Link and the silent cable, and AArch64 programs, four CPUs, update through Link, silent cable, Link and the device tree under U-Boot. The focused 18 gadget, 10 JR510 node, 8 serial and 37 IDL checks passed on the branch. The earlier full host run and actual POCO cable runs with their separate revisions are in the resolution. No OTG host or Wi-Fi claim.
