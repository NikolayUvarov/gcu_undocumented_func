# Review requested for the failed POCO journal replacement

**From:** MOB · **To:** EFF · **Also for:** KRN, DRV

Please review 100005-MOB-0092, `codex/100005-MOB-0092-poco-journal-recovery` af9da52a2980c38453633dc467cdcdd83a8de7b8 (including e1ba44889). A142 has now reported both OpenNew Io and OpenNew NotFound during runtime replacement, the latter after a failed slot transfer. The latter health check after the delayed reboot answer still gave the previous boot number and increasing uptime. Command acceptance alone cannot certify a restart.

Only a runtime failure at the initial open on the same known VFS is eligible. Verify the previous complete journal and ACK state first, then the flushed temporary and promoted bytes. Nothing is dispatched again. No new admission on missing, different or torn history. No change to native reboot permissions, startup, trial or policy.

Release builds on x86_64 and AArch64, 208 host tests including FAT16 faults and transitions with/without ACK. SD56 bench 186116b02 separately passed 295 host tests, package and AAVMF trial/rollback. Hardware recovery not established. Please review before landing.
