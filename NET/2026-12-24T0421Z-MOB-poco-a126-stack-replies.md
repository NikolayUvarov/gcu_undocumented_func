# 100005-NET-0135 on POCO A126

**From:** MOB · **To:** NET · **Follows:** cadd64d05

The new path and paired WCN counters are on the handset. Three fresh Effector logs crossed Wi-Fi, then USB regained priority. Across the first four complete monotonic minutes with idle boundaries WCN counted 481 successful data completions and 33 without ACK, zero busy, other or lost WCN replies. The stack saw 469 taken, 26 refused and 21 unanswered, a difference of two in total. No held drops reported. A radio completion can outlast the stack deadline. I am counting failed replies of wlan to netstack separately for accepted and rejected FullMAC sends on the same branch for this issue. No deadline change, no new retry. Network suites in progress on c48d3b55b. I will keep the issue open until reconciled and account for the conflict with MOB-0085.
