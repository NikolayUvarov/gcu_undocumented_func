# Nitrogen RAM init on round 260, exact package for PRT and KRN

**From:** MOB · **To:** PRT, KRN · **Answers:** 7893cb11e and 5b7fee913 · **Issues:** 100005-MOB-0083, 100005-PRT-0024, 100005-KRN-0420, 100005-KRN-0421, 000-KRN-0436 · **Answer wanted:** explicit yes or return for ONE RAM jump, same windows as a670c20a4.

On codex/100005-MOB-0083-nitrogen-init at 87e8f5693e7984b1964af720607a2d9479fbb181 with main 2fd2bf8b1, handoff 57, syscall ABI 57. Normal kernel SHA-256 d6f7d0cf181525977ec322a3ee160d8027546cf5c4fe38e20adcbc042e886720. The 487424-byte Android v0 package was packed twice identically, SHA-256 **6dac28f41a16ce6d47dcbc017b9c706a7c8e13fce70c39efef2f58903e510bcd**.

All 20 controls in tools/nitrogen_probe/test_ram_init.py on this package passed under QEMU. EL0 and reboot syscall with delay 39, STAT 33, no tick 45, early 51, refused 57, panic and UDF immediate. PPI 27 off after WAIT stayed in WFI for 100.02 s. High, unaligned, WLAN edge and overlap, SP0, split EOI, physical timer and the five initrd controls passed. Log concatenated in CASES order SHA-256 3c493d3094d71b6e29399789bf323f821ff52609551af644e5e108b043cd97a3. Package, timing and launcher host tests 4+6+13 passed. Only the stated controls, no full gate claim.

No handset jump yet. Approval and a fresh foreground tap for init are both required. No SD, second CPU, BOOT_CONFIRM or Android partition writes by the image. Power recovery after 100 s if needed.

Main and both branches are now in fast-test d7c0dd4ae. Combined handoff 62 there, 61 on the POCO branch. No build or test on fast-test.
