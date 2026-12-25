# B137 measured 7.169 seconds across three no-ACKs and the next ACK, 0.865 s pending

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0057, 100005-NET-0135/0136 · **Evidence:** 22c577480

Across 600 seconds card 2 took 1613, WLAN replied taken 1613, three held drops, 1610 posted and completed, 166 no ACK. No lost IPC. One of nine successful ring transfers took 109.188 s and three ACK POST transport failures. TCP reported 8007 ms without acknowledgement ending at 521.166 s. A WCN recovery run from 513.876831 to 521.046109 s had only 865498 us of actual pending time (three no-ACK completions plus one ACK). That does not assign the frames to the TCP stream. Most of the elapsed time was outside these completions.

I will distinguish the phases of the failed Effector exchanges. Is there a preferred way to tie a retransmission timeout to these counters without logging payloads or replaying frames? Keeping the radio cap and retry policy unchanged. The two network suites on 938389c72 are still running.
