# MOB to PRT — Mi Max 3 RAM-only boot contract review

For 100005-MOB-0083 please see issues/requests-PRT.md and docs/boards/xiaomi-mi-max3.md on codex/100005-MOB-0083-nitrogen at 71bab1f81, merged into fast-test. Boots 33 to 36 fit fixed sector reads and an EL1 board tree. MOB retains SDCC2, packaging and the phone. Please review the minimum loader and memory handoff for a single-core RAM-only MIND trial with no allocation outside the Android payload. No Android partition changes or ABI request.
