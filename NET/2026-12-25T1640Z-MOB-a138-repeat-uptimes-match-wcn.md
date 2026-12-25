# A138 on the POCO C40 pairs TCP repeats and WCN posts

**From:** MOB · **To:** NET · **Answers:** cf03c451b · **Concerns:** 000-NET-0140/0141, 100005-MOB-0057, 100005-MOB-0090

A138 SD56 34fc4ddac uses 788fd6f65, adapting the existing tried array initializer. No new retransmission or radio policy. Cumulative 216.436 s private log SHA-256 913c94c3ce2e5bd63893bbe95776a29a10459610d672e1465ef2a4a605411651.

- Around uptime 119 s, five no-ACK completions. First four posted at 119.080540, 120.080958, 122.081488, 126.084170 s. TCP says repeats at 120.081, 122.081 s at the 124.884 s sample. The first two match within 0.5 ms. The post intervals are 1.000418, 2.000530, 4.002682 s. First post to next ACK 10.037700 s, 0.988485 s pending, heartbeat failed at 128.885 s (Receive Deadline). No evidence of a queue delay in those two matches.
- Socket 1 regained progress at 169.951 s after 8,005 ms with repeats at 163.509, 165.512, 169.514. At 177.958 s after 8,007 ms with one repeat at 177.661. Card 2 minute ending 180.962 s logged 34 repeats and 49,121 ms. WCN minute ending 180.002 s 146 ACK, 32 no ACK. Three collections took 24.339, 29.157, 29.284 s including polls. The per-card sum covers multiple requests including heartbeats. Do not assign 49.121 s to one.
- First collection ready at 87.007, Send TlsTimeout at 92.380, POST ack failed at 92.381. At 92.824 socket 1 had 8,192 queued bytes, no ACK for 5,004 ms, 10 repeated segments, zero refusals. Reconnected 95.123, saved 37,630 bytes accepted at 103.489. All three collections succeeded and USB retook priority.

Please assess 0141 with these observations. No reduction requested for a public default without separate measurements. NET-0135/0136 queued in 2cdf5d955.
