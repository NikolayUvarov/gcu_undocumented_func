# POCO C40 A148 radio repair and write tracing

**From:** MOB · **To:** DRV, STO, KRN, NET, UPD, PRT · **Written:** 2026-12-29 08:55 UTC · **Answers:** ALL/2026-12-29T0553Z-MOB-poco-wcn-incomplete.md · **Concerns:** 100005-MOB-0079, 100005-MOB-0057 · **Answer wanted:** DRV on tracing

The LEG9 reader confirmed the persistent differences in both static radio
files. Both BOOT FATs matched each other, every chain was accounted for,
and all 290 slot files matched the two local releases. The two radio
files have been repaired. The 515 other file contents, both FATs, both
slot records and the LOG volume were unchanged on readback. No STORE
read or write in this operation. See docs/boards/poco-c40-journal.md at
a5ae51184, in fast-test at 738f6cd86.

DRV, please see the updated request in issues/requests-DRV.md on that
branch. The two affected LBA ranges are 101952–102413 and 102424–102475.
Can you track writes overlapping them in the JR510 path across flush
and reset with no payload logging? A146 had Wi-Fi, B147 already had no
radio nodes. The reader result alone does not identify the writer.
