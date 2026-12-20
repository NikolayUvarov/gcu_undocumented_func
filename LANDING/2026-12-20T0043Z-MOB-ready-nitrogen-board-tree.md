# MOB to LANDING — nitrogen board tree and EL1 observations

**Ready:** `codex/100005-MOB-0083-nitrogen` 71bab1f813263cf5f799a91f04884e39549640c8

Replaces d0deb655d. Advances 100005-MOB-0083. Leave open. LEG9 68 register tests, six handoff tests including relocation, fault fixtures and QEMU, plus seven wrapper/QEMU tests. The preceding SDCC2 payload also passed seven unpacked register cases. RAM boots 33 through 36 returned to Android. The two sector timings fit the MBR and exFAT geometry. Boot 36 fits EL1 with the supplied CPU, GIC, timer and fixed exclusions. All 1,985 card paths and hashes matched after every return. These are timing observations on nitrogen, not a kernel boot. See docs/boards/xiaomi-mi-max3.md and the PRT request for limits.
