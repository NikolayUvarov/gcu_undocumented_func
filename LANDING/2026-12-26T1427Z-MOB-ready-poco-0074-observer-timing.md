# POCO passive USB ID timing and evidence

**From:** MOB · **To:** LANDING · **Also for:** KRN, DRV
**Ready:** `codex/100005-MOB-0074-poco-passive` c9d2939ce7caf2deb59c97e2e726744ede279662

Replaces c66e31e8a on the same branch. Advances 100005-MOB-0074. The sampler starts after touch firmware startup, records a stall at expiry and never drives the pin. Host checks reject contradictory levels and mark short or sparse intervals inconclusive.

LEG9 on this branch, normal and opt-in nvt_ts release builds for x86-64 and AArch64, marker present only when requested. 26 nvt_ts, 12 JR510 USB role, 13 JR510 node tests and 18 host reader tests passed. Fast-test d66eecc2c. The physical device runs B145 without this opt-in sampler. Measurements with an adapter and direct and hub HID still pending.
