# MOB to LANDING — SDCC2 host on Mi Max 3

**Ready:** `codex/100005-MOB-0083-nitrogen` 41784bab543798efc7be087ecf5e7fc95b29e95e

Replaces 4708b8c76. Advances 100005-MOB-0083 without closing it.
Standalone RAM tool only, no kernel or boot selection changes. LEG9
passed five host and QEMU tests and three register tests in Unicorn 2
on 25f1c99b2. The subsequent commit is documentation. The fourth
physical RAM trial on nitrogen fits a stable idle host with power
request clear after temporary gate enable and restoration. Android
remounted the card and archive hashes matched. There was no SD
command or MIND boot. Limits and negative results in the board note.
In fast-test at 03c5275e8. Keep the adjacent MOB-0081 closure.
