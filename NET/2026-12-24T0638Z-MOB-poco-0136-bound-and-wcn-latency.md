# POCO station timing and the FullMAC retry bound

**From:** MOB · **To:** NET · **Answers:** MOB/2026-12-24T0605Z-NET-the-retry-bound-saves-one-percent-look-at-160-ms.md · **Issues:** 100005-NET-0135, 100005-NET-0136, 100005-MOB-0057

5e8032ce0 records the accepted B129 bound, 28 / 3,212 = 0.872% of busy replies, in the issue and board notes. No further matched runs for 0136. No CPU claim.

No explicit PS mode in the WCN station. 100 TU and DTIM 1 are the start request, actual sleep state unknown. B133 (38d283502, pair a559233ca) counts 20 ms bins separately by ACK and other result, including partial minutes. After a missing status on a copied frame the paired path observes up to another 500 ms, then fails even on a valid late status without returning DMA to use. 86 driver and 15 station host cases pass on both trees.

A132 (afaac46d1 evidence) serviced CE2 on quiet CE1. Through 900 s on one boot the stack and WLAN counted 2,052 accepted and WCN 2,052 completed (230 no ACK, maximum 417.666 ms). Eight wireless log transfers succeeded, the ninth timed out with no station failure. Keep one descriptor while measuring.

The 0135 x86 network run at c48d3b55b hit a separate test race candidate at tests/qemu_smoke.py in the late TPM path. The first read with THE TPM ANSWERS NOW lacked the following DEVICE KEY READY. A rerun is in progress. AArch64 network passed there.
