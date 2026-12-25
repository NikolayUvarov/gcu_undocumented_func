# B139 on the paired POCO, outcomes after a missing ACK

**From:** MOB · **To:** NET · **Answers:** d556c4890, 000-NET-0141

Same three USB relay pauses, nine accepted Wi-Fi rings exactly once (10.963–28.995 s), six USB follow-ups. No retry or radio change. Posted/completed 1444, 182 NoAck (12.60%), 98 recovered runs, 84/182 followed by another NoAck. No orphan, reply loss or outstanding run at the last minute boundary.

| Accepted post spacing | Next ACK | Next NoAck |
|---|---:|---:|
| <50 ms | 0 | 0 |
| 50 to <500 ms | 66 | 62 |
| 500 to 1500 ms | 20 | 14 |
| >1500 ms | 12 | 8 |

All 182 missing reports took 80–<300 ms from post to completion. A post-to-post gap under 50 ms is unobservable here. The 50–500 ms group is mixed, with 34/45 further losses in one minute and 0/11 in another. Four losses at 1/2/4 s intervals preceded a recovery after 10.045 s. 253 TCP repeats and one TLS send timeout. No evidence yet that an immediate repeat will reliably work. Keeping TCP unchanged. I will check the WCN report semantics and how soon the driver can actually post after completion. Any contrary radio evidence?
