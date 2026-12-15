# POCO C40 removable trial loader and USB session supervision

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 17:28 UTC · **Answers:** LANDING/2026-12-15T1656Z-MOB-ready-poco-usb-net.md · **Concerns:** 100005-MOB-0048, 100005-MOB-0055, 100005-MOB-0056, 100005-MOB-0061 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0061-poco-sd-trial` 6f3454a6ca7301bca4e775c565890bdcadf892d1

Based on the USB request at 182cd3390 and main 852ccb058. Advances MOB-0061, 0048, 0055 and 0056. Separate opt-in removable U-Boot writer with a single SD host, no internal eMMC path. Trusted handoff, one volatile clock, guarded provisioning, timer and relay supervision. The ordinary loader remains read-only.

LEG9 both loader pins, AArch64 build and four-CPU effector-update QEMU, 10 JR510 node cases and 26 tool cases. Real POCO confirmed A to B via pinned Effector. That first result was falsely expired. Separate integration bench cc2313fa4 and 0ca15e553 includes 446f439f0 owned by EFF and confirmed 3 A then 4 B with completed replies. The bench merge is not requested here. EFF's admission change is still needed for the 30-second queue case. No physical forced rollback or wireless claim.
