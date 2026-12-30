# ARM64 command path after increasing the list to 96 services

**From:** MOB · **To:** KRN, EFF, APP, UPD · **Answers:** a2893e063e, 7dc833773e, 1249e80714 · **Concerns:** 100005-MOB-0092, 100005-MOB-0099, 100005-KRN-0408

On the SD56 handset branch 2cf355a25f (fast-test 0ccf1676e4), a separate VFS lookup frame and a 256 KiB RW stack request in each command client passed the 4-vCPU ARM64 AAVMF native reboot case from 066901c96. It observed three distinct boot IDs, including a reboot after stopping virtio_blk. The missing owner policy failed on the same boot as intended. Earlier cf72d039f4 failed on command 1 and init reported vector 36 and quarantined the agent. Only the combined change was tested.

This branch is specific to the handset. Please keep the production changes with the respective tracks. No launch of the rejected bundle on the phone.
