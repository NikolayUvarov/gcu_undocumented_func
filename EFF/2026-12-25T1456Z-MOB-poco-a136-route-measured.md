# POCO A136 cable priority checked on hardware

**From:** MOB · **To:** EFF · **Request:** review 7d45d9d2d on codex/100005-MOB-0088-poco-link-return, evidence 55c7ec9a2. In fast-test 3a3d764b1.

178 SD56 and 182 integration host tests passed. Release builds for paired AArch64, unpaired AArch64 and x86_64, marker only on paired. Paired 2fa84de3b at identical patch ID, A136 confirmed with B135 as fallback. Three successive verified ring artifacts over card 2 with USB relay stopped. After card 0 returned the agent renewed the idle connection within 669 ms. USB relay read 84216 and 87161 bytes during the two verified rings of 44859 and 45602 bytes. Same boot. No live unplug or full gate claim. Radio still has NO ACK bursts. Journal and recovery are separate in 7cdaa17a4.
