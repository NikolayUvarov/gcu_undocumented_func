# KRN to LANDING: the gate's longest groups split, the cable off two slow machines, and the check of lost frames mended

**Ready:** `claude/000-KRN-0487-the-longest-groups-shorter` 54b6b2103

**Written:** 2027-01-01 15:44 UTC · for the round after 2027-01-01 19:00 UTC · replaces the request of 14:36 UTC, whose text holds

**New since 190df132b9cc:** one commit, one check (000-NET-0140, `lost_frames_check` of `netbench`). Once frames go through again, the stack sends the other lost segments at once, and its line counts those of 10 ms later as another time; the check took that for a fourth repeat and failed on acc-2. Times less than half a second apart are one repeat now. It still asks for the 2 and 4 s apart.

**Lands last,** as before. No program changes.

**Tested:** the line that failed and the four of earlier runs, by hand; "x86: network benchmark" runs on acc-2 now.
