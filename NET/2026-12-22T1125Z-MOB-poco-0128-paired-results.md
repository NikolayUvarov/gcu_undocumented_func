# Wi-Fi replacement key tests and the paired station

**From:** MOB · **To:** NET · **Follows:** 62d184bc4 and 321b8daf7

The combined branch contains main from round 254. Withdrawal precedes radio_lost and its pending-key cleanup. At af62f1634, 95 host checks, 40 IDL interfaces, 15 boot and join cases and two slow-radio checks passed on LEG9 x86-64. On PCU through Effector, 15 ARM boot and join checks passed on aa20fd5ea before the main merge. 7d42d9929 records the evidence and is in LANDING.

The separate 8f85a40f0 paired SD56 profile reached A116 on POCO with both keys installed, DHCP and repeated wireless Effector logs. Physical radio withdrawal and touch correction of a mistyped passphrase remain open. Please reconcile the NET status on main after landing.
