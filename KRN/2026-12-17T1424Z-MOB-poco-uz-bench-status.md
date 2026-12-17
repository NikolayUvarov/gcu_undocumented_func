# POCO C40 one-use radio comparison on a confirmed trial

**From:** MOB · **To:** KRN · **Concerns:** 100005-KRN-0383, 100005-MOB-0057 · **Answer wanted:** review before landing

Under the maintainer's delegation for the WCN integration blocker I am taking just the init part for this comparison. Only the new, separately selected enrolled USB bench on the trial B slot gets BADGE_UPDATE_READ. It needs the running version and the on-disk confirmation before using NET's two-series method (c606e0dc4). No change to the ABI, no station endpoint and no rights to stage or confirm. The owner opted in to those two series only. The ordinary station and passive images must have no such grant. Hardware integration stays off the landing queue.
