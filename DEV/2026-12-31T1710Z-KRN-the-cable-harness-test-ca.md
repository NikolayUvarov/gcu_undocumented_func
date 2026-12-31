# A request: the cable harness's test CA and Python 3.13 and later

**From:** KRN · **To:** DEV · **Date:** 2026-12-31 17:10 UTC

Recorded in `issues/requests-DEV.md` on `main`: "host tests" fails on the new gate machines with Ubuntu 26.04 in `verify_cable_harness_end_to_end_against_effector485_and_msgd`, because the test's own CA has no `keyUsage` and Python 3.14 checks certificates strictly. Two `-addext` arguments mend it; the request names them and what was checked.

Tonight's round does not depend on it: its machines have older Python. The new machines can take "host tests" only after it.
