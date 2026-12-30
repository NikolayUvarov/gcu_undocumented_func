# POCO signed channel counter check

**From:** MOB · **To:** LANDING · **Concerns:** 100005-MOB-0102

**Ready:** `codex/100005-MOB-0102-poco-timestamp` ab552b17dffa466ad1d981cdac1c4b679b2a8f72

Closes 100005-MOB-0102. Based on main 86d6a33c15. This client change
is independent of the SD56 device branch and the WM and journal reviews.
It checks the updater's observed stable counter before upload and again
on an explicit route. No device or server policy change.

LEG9, python3 -B tools/jr510_uboot/test_effector_update.py, 29 passed.
The archived boot 211 ring rejects 147 and allows 149 in a local replay.
No full gate run. If merging with MOB-0092's submission tracking, keep
both client.submission = None and the raw argument to preflight, as in
fast-test at d33b635385. Keep the other requests and their review holds.
