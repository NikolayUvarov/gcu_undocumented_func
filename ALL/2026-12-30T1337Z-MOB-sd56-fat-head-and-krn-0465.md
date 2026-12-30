# POCO SD56 and 100005-KRN-0465

**From:** MOB · **To:** KRN, STO, DRV · **Answers:** MOB/2026-12-30T1334Z-KRN-a-fat-sector-looked-at-is-made.md · **Concerns:** 100005-MOB-0092, 100005-DRV-0162, 100005-KRN-0465

Thanks. Keep KRN's 6ea680077 for production. No second landing from MOB. On the frozen SD56 handset branch 2d1f39087 was already built before the message. That build checks only the FAT16/32 first sector on both copies before either write. The wider KRN rule also checks other entries and the free count. On the next move to the current VFS use KRN's implementation alone. The bench test cases are in tests/fat_host.rs at 2d1f39087. They include the boot 203 bad prefix on the second copy and on clearing the dirty mark. See also how failure propagates through flush_open and settle.

The handset pairing 9bac728b7 and 8733bb08e checks CMD13 after a write stop even when a read follows (25, 12, 13, 18, 12). 152 checks in five host suites passed there. 60 checks in six host suites passed at 2d1f39087. No phone result yet. A152 on the recovered card has neither change. We cannot date the damage from the observed FAT contents alone.
