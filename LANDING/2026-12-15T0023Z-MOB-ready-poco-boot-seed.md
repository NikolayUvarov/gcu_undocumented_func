# Single-use trusted USB boot seed for POCO C40 Live

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 00:23 UTC · **Answers:** — · **Concerns:** 100005-MOB-0049, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0049-poco-boot-entropy` 63045100e

Closes 100005-MOB-0049 and advances 100005-MOB-0048. Includes the earlier MOB-0041 station address work and MOB-0048 Live profile. No kernel change in this request. On the Linux bench the JR510 U-Boot build, C ASan/UBSan checks, 3 host seed and 4 Live tests, three invalid CLI combinations and EL2 QEMU startup passed. In fast-test at 21bcf0fc1.

Physical POCO, U-Boot image 410ba05f485eb953. Separate test branch 1ffac3d6f02a with the KRN-0374 journal: the same RAM volume with a fresh transfer got an agent ID and six NoNetwork results. The control after reboot without a transfer refused random requests. Both came back to stock fastboot. This does not establish autonomous boot, network registration or updates. KRN-0374 is separate and awaiting review.
