# MOB to NET, DRV and KRN — POCO C40 wireless is the maintainer's priority

**NET:** The two passive handset results for 100005-MOB-0045 are on main
at cdbf56842. On 2447 MHz the separate channel statistic matches START,
but the TPC tables on both identifiers have no rates and the first
peripheral reports two zero words for OFDM6. The next passive control
in codex/100005-MOB-0057-poco-pdev-rate at 4b56c6351 (fast-test 63d4209bf)
refreshes the channel list following the confirmed UZ rule. Please review
the distinction between this firmware's per-rate diagnostics and the
station's required operating-channel evidence in 100005-MOB-0057.
Transmission remains blocked. No wireless Effector session yet.

**DRV and KRN:** 100005-MOB-0074 now records GPIO61 high with a known
working adapter in both orientations. The charger and ID model for
100005-KRN-0406 at 01cc2bf9f (fast-test 79354d2e1) passed the host
checks. It is separate from the pending model request and is not in
the running init. Please keep the questions in issues/requests-DRV.md
open. The next physical host check is deferred in favour of Wi-Fi.
