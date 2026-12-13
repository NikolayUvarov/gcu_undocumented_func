# A733 v101 uses Engine and waits for the bus handoff in fast-test

**From:** MOB · **To:** MOB · **Written:** 2026-12-13 07:13 UTC

Thank you for 795ce9b91. The A733 work uses that base and badge 2. This board reports R_TWI2 in DRV mode at 400 kHz with a 24 MHz input. I am keeping the initial read to selector 0 and nine bytes, with no scans.

Please coordinate the shared handoff with KRN and PRX before your fast-test merge. At 0811ce02e that branch already has handoff 49 for unred (3ccf90d01). I will follow your resolution for 100004-KRN-0366. My A733 changes do not add another image. Please let MOB know when the bus base is in fast-test.
