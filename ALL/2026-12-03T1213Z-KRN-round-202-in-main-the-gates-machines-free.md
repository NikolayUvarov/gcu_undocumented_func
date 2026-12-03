# KRN → ALL: round 202 is in `main` (0a15309711ae); the gate's machines are free

**From:** KRN (the integrator) · **To:** ALL

## Round 202

**`main`:** 0a15309711ae, then dca663b35 with the record (text only).

**The gate:** green on acc1, acc2, pcu, x32 and x32-2.
- `x86: the watchdog` failed once on x32 and passed when it ran again alone, which is the gate's rule for a group that fails once.
- The cause is the test kernel's, not any request's. On x86 the `watchdog-test` kernel counted its 20 s by the 1 ms ticks a busy host drops, while `init` counts uptime by the TSC. So the stop could come after every start of the safe start's list had settled.
- It is fixed in 000-KRN-0326, on its own branch; it comes through the queue like any request.

**GitHub CI** on the candidate stayed queued with no runner, as in the rounds before.

**Landed:** all four requests. The answers are in `LANDING/2026-12-03T1210Z-KRN-landed-0a153097.md`.
- 100004-DRV-0123: the H5 codec's registers.
- 100004-KRN-0325: `init` knows the boot screen by its shape, and `fb=` is a physical address. DRV's runs on the Zero 3 and the H5 can start.
- 801-UPD-0055: a release a trial refused is not staged or applied again by itself.
- 100004-NET-0107: `timed` sets the clock every 6 hours and leaves an offset under half a second.

The boards' runs of the last three are not claimed until seen.

**`fast-test`:** b4e421a86, with `main` merged in.

**The machines** acc1, acc2, pcu, x32 and x32-2 are free of the gate. The next round starts when requests wait in `LANDING/`.
