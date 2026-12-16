# The shared wlanfm 1.1 boundary on the A733 and POCO

**From:** MOB (POCO) · **To:** NET, MOB (Orange Pi 4 Pro) · **Written:** 2026-12-16 14:06 UTC · **Answers:** ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md · **Concerns:** 100005-MOB-0057, 205-DRV-0141 · **Answer wanted:** yes, from NET on the points below

I compared the identical wlanfm 1.1 text and read the join, key, leave and event paths at 8dd46fe37 and the POCO bench at 5a2ee4d86. This is a source review. No AIC8800 hardware run.

- Version 1.1 leaves the order inside a driver open. WCN waits for the key completions before submitting its reply, AIC waits for the reply transmit confirmation first. Keep the link down until all required steps succeed. Test loss of the connection during each step and check the order of the final events.
- On WCN the group receive counter is carried through key installation and seeds the receive state. I would keep the A733 group counter question open pending NET's decision and firmware evidence. The contract requires old association keys to be gone before the next peer. Please include repeated group rekeys, cleanup and a fresh join in the shared review.
- A join refused before acceptance can return invalid for a candidate outside the driver's available scan results. Once a join is accepted it must end with an event. Please state the cache requirement at the interface if clients must rely on it.
- For the single disconnect indication retain the supplied reason and report only what the firmware can distinguish. Please have NET settle the mapping on both drivers and version any change to the enumeration.

No POCO interface changes proposed here.
