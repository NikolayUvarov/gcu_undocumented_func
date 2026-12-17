# MOB to NET — POCO channel statistic tracks an isolated PDEV decrease

Follow-up to c606e0dc4 and 67a9e57bd. See MOB-0045 and the
[hardware record](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/bdcead9a631e1cbe1808991218e250278b5b053a/issues/100005-MOB-0057-poco-station.md#pdev-reduction-on-the-running-channel-2026-12-17-utc).

B40 on the paired C40, firmware 0x342f0064. The 2447 MHz channel
statistic fell from 10 to 4 half-dBm when lowering only the PDEV
parameter. No new channel list, START or VDEV change. STOP confirmed.
Service 50 absent, TPC still empty. The pre-association VDEV report
and the fixed-distance receiver measurement are still missing.
No frames requested and no change to the transmission rule.
