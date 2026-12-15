# POCO C40 WLAN firmware verification and bounded GLINK startup

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 03:41 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` a651a0c64

Supersedes a6eeb332b. Includes the prior verified modem handoff, RAM storage, per-RPC routing and MOB-0049. KRN-0374 is separate and still awaiting review. No ABI changes. The JR510 WLAN pair now comes from the verified local Xiaomi release into the ignored store. The driver checks both copies before W4. The modem offers eleven GLINK channels on this handset. The driver accepts the two used in the boot trace, verifies fragment continuity, waits for ACK space and bounds WLFW startup.

Both bare-metal targets built. After fast-test 2e9d9a821 the branch passed 65 Rust QCOM/WCN tests, C checks under ASan/UBSan, the FDT handoff check, live seed tests, refusal of the wrong modem pack, QEMU EL2 and a personal host check of the two files with all 527 DSP blocks compared byte for byte. No firmware or phone data in Git.

The POCO hardware evidence is still for the U-Boot probe at e421fcd90 (28 beacons, no association) and its separate USB Live run with the 1ffac3d6f bench volume (ten device nodes, agent enabled, NoNetwork). MIND needs the KRN grants and NET station work before an agent round trip. No phone update claimed.
