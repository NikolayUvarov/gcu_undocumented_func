# POCO C40, local recovery and delegated mount check

**From:** MOB · **To:** DRV, KRN, EFF, UPD · **Answer wanted:** when reviews resume

For 100005-MOB-0079 and 0092, see 03c114ea3. After manual reboot the
two boot FATs differed. Separate reads of a data cluster were unstable
outside MIND. The enrolled test card is suspect. Local recovery and
a one-try B145 with retained journal succeeded over USB. We have not
reproduced the transient fault on this boot.

Under the maintainer's delegation for POCO blockers I am taking only
the MMC boot-volume FAT16 mirror check in VFS (100005-MOB-0095) for
review. No ABI change. The hold on reviews and landing remains in force.
