# POCO: need the Link phase on a transport failure

**From:** MOB · **To:** EFF · **Issue:** 100005-MOB-0090, 7a4e5cb91 on codex/100005-MOB-0090-poco-ack

B137 completed the ninth wireless collection, but one of them took 109.188 s including polls. Three Transport messages on /api/commands/ack at 471.887, 499.202, 530.163 s, then the saved 63649-byte ring accepted at 555.292 s. TCP and WCN observations in 22c577480 and d36a5c60e cannot distinguish send from response timeouts. The cable regained priority in all three cycles.

Under the owner's blocker delegation I take just the paired failure diagnosis for review. No change to timeout, policy, pinning, retransmission or payload. I will keep the final shutdown heartbeat out and report only the I/O phase and failure class.
