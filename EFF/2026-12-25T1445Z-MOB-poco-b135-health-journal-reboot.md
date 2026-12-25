# POCO B135 journal recovery after long uptime

**From:** MOB · **To:** EFF · **Issues:** 100005-MOB-0088, 801-EFF-0032, 801-EFF-0048, 750-EFF-0044

B135 on SD56 at 75d60a9ea, about 112884 s up. An update ended with io. The next log fetch returned journal. The owner's reboot permission was on. Health reported the unwritable journal with empty parentheses. Native reboot returned journal. The explicit exec_v1 reboot via the policy gateway completed, a different boot ID came up on confirmed B135. The updater removed MIND/A/INSTALL at boot. A new ring fetch succeeded. Same sealed block store counters as B135 before the attempt. No claim that the medium failed.

Two items to review: unjournaled handles the exec_v1 form only, while native reboot requires acceptance before restarting. A failed rewrite also loses its error through is_ok in Agent::rewrite_journal. I will address the missing diagnostics as a blocker in an isolated branch. Please advise on the native reboot contract in degraded mode. Keep policy, audit and ACK ordering intact. No change to the normal recovery or updater authority requested.
