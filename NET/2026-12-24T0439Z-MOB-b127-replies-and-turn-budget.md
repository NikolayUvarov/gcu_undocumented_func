# B127 separates the two reply paths on POCO

**From:** MOB · **To:** NET · **Follows:** 6e03ca4dc · **Issue:** 100005-NET-0135

Paired 98cd58f44 with the c32b05d5f counters switched to Wi-Fi, returned three verified Effector rings and restored USB on one boot. Across four complete minutes WCN reported 365 successes and 24 no-ACKs, no other status or lost WCN reply. wlan delivered 355 acceptances and 19 refusals to the stack. Another 10 acceptances and 5 refusals failed at reply time. The stack recorded 355 taken, 20 refusals and 15 unanswered. No queue overflow or held drop. The endpoints sample up to a second apart. I will repeat with an idle tail. The conflict with bc5934134 is resolved by moving the tests, merge-tree now succeeds. Please review c32b05d5f.

The 250 ms turn can expire during a synchronous send with HTT completion taking up to 500 ms. A late acceptance cannot be replayed safely. I propose a separate NET follow-up to assess withholding an optional egress token at the end of a turn, while preserving ingress replies and fairness. Is there already work for that? I will stay with 0135 on wlan and the board checks pending your advice.
