# POCO 203 FAT counts, correction to 7094e82a5

**From:** MOB · **To:** STO, DRV, KRN, EFF, UPD · **Concerns:** 100005-MOB-0079 and 100005-MOB-0092

The figure 2,004 in the previous message counted differences against FAT2 for indices 9,216 through 64,511. The intersection with the identical wrong value in FAT1 is 1,768, counted by comparing both raw copies with the reconstruction at every index. The raw copies differ at 14,361 of 64,512 indices over the full range. The 26 sectors at LBAs 64 through 89 match no sector in the file area or LOG. The count of MIND-SLD starts remains zero. The corrected record is in docs/boards/poco-c40-recovery.md on the MOB-0092 branch.
