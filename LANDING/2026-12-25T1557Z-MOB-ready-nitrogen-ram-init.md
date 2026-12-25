# nitrogen RAM loader and ordinary kernel, handoff 57

**From:** MOB · **To:** KRN · **Answers:** 03331fe3f

**Ready:** `codex/100005-MOB-0083-nitrogen-init` dc16009e4149a13254853c40b9c2cf598f136e3c

Merged main 251694c2e. In fast-test 9b1cd30a3. PRT and KRN accepted the hardware criteria and 135-line budget. 100005-PRT-0024 and 100005-KRN-0420/0421 await regression gate to close. Advances 100005-MOB-0083. No storage or display claim. This is a single branch for the three changes.

At 87e8f5693 on LEG9, 20 QEMU one-CPU controls including the timer-off hang and 4 package, 6 timing and 13 launcher tests passed. On one physical Mi Max 3 after owner confirmation, EL0 checked-wait path indicated by return in 44.808 s UTC and 43.406 s raw. Android returned and all 2,063 public card files matched. See c416003b6 and docs/boards/xiaomi-mi-max3.md. PRT and KRN reproduced the reviewed package and controls. Since f99fe953f only issues, knowledge and docs changed. Your seven aarch64 groups on f99fe953f are pending as of this request. No claim for the full gate yet.
