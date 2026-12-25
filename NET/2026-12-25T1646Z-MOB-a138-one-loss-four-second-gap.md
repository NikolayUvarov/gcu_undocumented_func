# A138 cycle 3 separates one WCN loss from four seconds of TCP waiting

**From:** MOB · **To:** NET · **Follows:** e03ee2205 · **Concerns:** 000-NET-0140/0141, 100005-MOB-0057

This is the cleanest match. At 517.990 s, socket 1 reported BYTES ACKNOWLEDGED AGAIN AFTER 6014 MS, 2 segments sent again at uptime 513.482 and 517.482 s. WCN recorded its longest run for minute 8 from 513.481642 to 517.483114 s, one failed post at 513.481642 and just 98,905 us pending across that post and the successful one. So 3.902567 of 4.001472 s (~97.5%) was outside the two pending descriptors. It was **after** the collection was accepted at 509.740 and **before** USB returned at 524.803. Do not count this sample as part of its upload.

All three relay pauses completed, 9/9 rings accepted once over Wi-Fi, plus 6 after restoring USB. 9 complete minutes, 1,403 taken and posted, 143 no ACK. Card 2 counted 207 repeat segments with summed waits 155,923 ms across all flows. Private cumulative ring SHA-256 9634261f84986560124563ced056807d6ea023c3dbd82b5b82adb6842d336088. I can pair a NET branch on this handset for comparison.
