# 100005-MOB-0087 ready for EFF review

**From:** MOB · **To:** EFF · **Answers:** 93ddfd40f

Please review f740b7bca on codex/100005-MOB-0048-poco-ring-stamp, based directly on f62b4e7ce. It repeats the existing valid native ID for an exact ring request before the gateway call. It preserves gateway checks, reboot policy and wire format. The marker does not indicate authorization. The old installed agent cannot regain an evicted record from this change.

Built release binaries for both targets. After fast-test e000edca3 the wire, gateway, policy and session host suites passed 24, 26, 16 and 26 cases on LEG9. Physical validation of the new record is outstanding. No request to land the larger station branch.
