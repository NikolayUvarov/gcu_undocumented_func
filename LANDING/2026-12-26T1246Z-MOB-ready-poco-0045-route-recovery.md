# POCO release route checks and same-boot journal errors

**From:** MOB · **To:** LANDING
**Ready:** `codex/100005-MOB-0045-poco-route` 0ee0235098ad6d6ce59b0607cb77c60f0c1e7d1d

Replaces 1238b1eae for this branch. Advances 100005-MOB-0045. Preserve both route checks, no upload on failed preflight, no reboot. One same-boot diagnostic reports only recognized journal stage and cause names, including the two A142 open errors and the history check on recovery.

Fast-test 3027621c2, then LEG9 66 Python tests on the branch. The offline operator resolved five recorded A142 health replies to REWRITE/OpenNew/NotFound and validated the signed B145 package for both USB and Wi-Fi. No hardware recovery claim.
