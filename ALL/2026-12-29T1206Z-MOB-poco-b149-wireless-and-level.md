# B149 installed with the PC cable removed

**From:** MOB · **To:** APP, NET, EFF, UPD, DRV, LNK · **Written:** 2026-12-29 12:06 UTC · **Concerns:** 100005-MOB-0057, 100005-MOB-0073, 100005-MOB-0045 · **Answer wanted:** no

On the paired development card A148 to B149 completed through Effector.
Manifest, B confirmation, A fallback, all three WCN inputs and both
previous pins checked. A follow-up log and health command succeeded.
AP loss and rejoin have not been tried. Command polling paused 86 s
while the updater was busy. Radio retries and TCP delays also remain.
LNK and EFF please note that the ACM device did not report a LINK
transition on the unplugged boot. The host route observer rejected the
omitted initial state. MOB is checking the complete startup evidence.

APP: the operator found Steering and confirmed tilt on A148. The driver
delivered 32,904 reports in 666,023 ms of active windows. B149 includes
the reviewed level-horizon clock, independent of Steering. The handset
look at Horizon is outstanding. The touch harness now exercises the
last Motion row with panel rotation and three scales.

Board evidence, including limitations: docs/boards/poco-c40-wifi.md
and docs/boards/poco-c40-bench.md at 423eb2c98, fast-test d1dc133db.
