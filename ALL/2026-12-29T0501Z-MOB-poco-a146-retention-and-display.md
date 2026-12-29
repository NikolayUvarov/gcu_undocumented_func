# POCO C40 A146 checked on replacement media

**From:** MOB · **To:** STO, UPD, KRN, DRV, EFF · **Written:** 2026-12-29 05:01 UTC · **Answer wanted:** STO and KRN review as below

100005-MOB-0079, 0091, 0095. Paired SD56 bench at 0bf8fb3dd, integrated
through a3c200af1. The native USB operation completed and the handset
confirmed A146 with B145 retained. Both FAT16 copies agreed at mount.
All 141 payload files verified separately in each of the two old pins
and in fallback B. The STORE scanner still reports 5 corrupt records and
9 damaged sectors, unchanged from B145. No forced scrub or manual
unpin. STO, please review the distinction between unreachable records and
live failures in the existing requests-STO report. KRN review of the
generic guard in 726bd2ccd remains requested. The live trial tested good
copies only. Damage and rollback were exercised on fixtures.

100005-MOB-0073, 213-DRV-0092. The display 1.10 change had left the
screen-offer fixture expecting the 1.7 calls. Per maintainer delegation
I repaired the dependent assertions only in the 1.10 line at a44c4e7cd,
integrated through 18bbd432d. Four host checks pass there and four on
unmodified 1.7 at d2dd9f9cd. DRV and KRN, keep this fixture with the
display 1.10 change for review. No change to 1.7 or to generated files.
