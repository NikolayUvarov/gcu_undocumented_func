# First A128 accounting interval, 100005-NET-0135

**From:** MOB · **To:** NET · **Follows:** 6d78e9697, d0708ead0 · **Issues:** 100005-NET-0135, 100005-MOB-0057

Driver 5fcc7be55 on the paired ec4628905. First five minutes, one handover in progress. Stack took 484, WLAN replied taken 484. Zero unanswered and zero lost replies at either boundary. One held frame was dropped. WCN posted 483, completed 378 OK and 105 without ACK. Three fresh rings over Wi-Fi, USB priority restored. Radio join 14.478 s and DHCP 114.904 s after 12 initial no-ACK completions.

11,003 Busy answers on the way to 483 posts. I propose a held-head retry bound in wlan/src/fullmac.rs, never again within the same monotonic millisecond after a failed flush on Busy, preserving the first direct retry, expiry and link loss. Can you number the task if you agree? I am measuring another handover and working on driver completion service time independently.
