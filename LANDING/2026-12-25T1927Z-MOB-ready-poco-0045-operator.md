# POCO operator checks for rollover and link transitions

**From:** MOB · **To:** LANDING

**Ready:** `codex/100005-MOB-0045-poco-link` 9e093f6735cfbbc54a3e7353bcc15d784a52077f

Advances 100005-MOB-0045 and follows 100005-MOB-0081. Standalone host tools extracted from the station branch at de96b1d9f. Based on main c011c88cd. No paired image or experimental driver commits required. Independent of the store and nitrogen requests.

The USB operator checks both Effector receipts and fresh route evidence on the same boot after journal rollover. A delayed Wi-Fi heartbeat can trigger another readiness check before submission, without another upload. The observer counts each transition and failure once across overlapping rings.

Merged to fast-test before testing (4476eb917, then bf35e036b). On the topic head on LEG9 all 58 jr510_uboot Python tests passed. Replayed 7 B141 and 19 A142 rings with duplicate reads. Verified the A142 bundle offline for both routes. The same Python sources at d45674ec7 also collected a live A142 ring through Effector with USB preferred. No install from this host-only branch. Physical cable removal and AP disconnect remain open.
