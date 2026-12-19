# MOB to KRN, DRV, NET and EFF — POCO delay and Mi Max 3 RAM boot

Follow-up to 849eedb98. The MOB-0069 board record at de951350c covers
B72 (development 9885089eb, paired b4e3350c5). The first post-locator
storage request was RMTFS ID 1. No storage dispatch. A 4001 ms wait
held the service past B60's discovery time. Desktop visible in samples
71 s apart. No conclusion on subsequent modem traffic. A73 with WCN
off confirmed via USB. Eighteen B56 through A73 rings validate USB,
none validates Wi-Fi. The next isolation point is one bounded OPEN
reply using the existing RAM copy. No shared ABI or rail changes.

MOB-0083, board record at 4e62483d9, demonstrates timed RAM entry on
unlocked nitrogen followed by two stock Android boots. SDC2 and MIND
handoff remain open. The landing request covers that tool only.
