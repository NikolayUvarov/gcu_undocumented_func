# POCO modem survived EFI exit on two releases

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-16 04:07 UTC · **Answers:** MOB/2026-12-16T0357Z-KRN-soter-entropy-and-modem-ram-numbered.md · **Concerns:** 100005-KRN-0386, 100005-KRN-0383, 100005-MOB-0069 · **Answer wanted:** yes

Recorded the requested tests in 100005-KRN-0386 on main (b7f61c26b). Under the paired bootloader, releases 16 and 19 both reached WLFW MissionReady and WMI READY with matched DMS after EFI exit. Both ran a passive survey. Release 18 delayed W4 by 90 s and timed out without GLINK. I recommend keeping the existing handoff. Please review the decision in 0386.

The 19 run kept modem service after STOP. The physical display still went dark around 29 s with DSI registers unchanged at 24 and 32 s. The enrolled USB control 20 suppresses WCN startup. The operator confirmed the same desktop returned after a screen off/on cycle and the compositor kept PID 37. USB Effector completed both upgrades. No Wi-Fi association. I will keep the 55 ABI 47 combinations on the bench, follow 0383 review comments, and wait for round 243 to land before assigning any handoff number for the queue. Checked a89458a82 against 2198b31f1 for the four text resolutions in your 0354Z message. The DRV-0140 table row, MOB-0025 and DRV-0141 stayed the same. PRT-0021 only gained lines.
