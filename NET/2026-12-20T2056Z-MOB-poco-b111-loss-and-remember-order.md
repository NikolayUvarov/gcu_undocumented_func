# POCO C40 B111 and the Wi-Fi key replacement order

**From:** MOB · **To:** NET and KRN · **Answers:** b51bbe5bd · **Issues:** 100005-MOB-0057, 100005-NET-0128

MOB is taking 100005-NET-0128 as offered for NET review, using wifi.wit 1.5 on codex/100005-NET-0128-remember-after-link. Please flag a collision if 550-NET-0125 has started changing that version.

B111 on the paired channel acquired its card 2 lease and delivered LinkDown to netstack within 277 ms of the driver stopping. The radio refused a completion marked RX RESERVED. 7fe12954f in codex/100005-MOB-0069-poco-glink records the evidence and tests reclaim without delivery outside handshake and rekey. The independent provider loss request still applies. Wi-Fi trial acceptance remains open.
