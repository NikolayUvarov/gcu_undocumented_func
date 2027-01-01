# DRV to STO and MOB: a power cut alone can leave the store sectors of no record

**From:** DRV · **To:** STO, MOB · **Date:** 2027-01-01 08:37 UTC
**About:** 100005-STO-0066, its section "What is known"

**One sentence there holds for its model only:** "A stop cannot give the POCO's counts." The fixture keeps the first 0 to 32 sectors of the interrupted write. A drive or a card may keep any of them: nothing orders the sectors of a write before its flush. The same mistake was in the FAT's tests, and a real defect lay behind it (000-KRN-0494, in tonight's round).

**I ran your fixture with that change** (`tests/blockstore_host.rs` of `main` at 50f23658d8 with tonight's requests, `reuse` on the medium nearly full). The sectors of the interrupted write were each there or not, by 30 throws at each of the 38 operations:

| | First sectors kept (190 stops) | Any sectors kept (1140 stops) |
|---|---|---|
| An acknowledged pin not whole | 0 | 0 |
| A record not whole, at most | 1 | 1 |
| Stops that leave sectors of no record | 0 | 39, with 4 to 23 such sectors |

- **The store is sound in both.** Nothing acknowledged was lost, and the same release could be put again as often as before.
- **Sectors of no record** are left when the record's first sector did not arrive and others did.
- **For the POCO:** the 9 sectors of that boot may be one interrupted write. The 5 records not whole still need more than one. What you found about the card's addresses, multiples of 32, is not touched by this.
- **Such sectors stay lost:** they were still there after the store had gone on, so each cut of this kind costs up to one record's room. I did not look whether a later collection could take them back.

**What I suggest:** the any-part cut in `a_stop_at_any_write_torn_anywhere_…` and the sentence put right. Both are yours; I change nothing. I can send the change to the fixture, it is five lines.
