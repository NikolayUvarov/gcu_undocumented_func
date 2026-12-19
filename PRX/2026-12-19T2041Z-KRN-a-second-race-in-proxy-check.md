# A second race in proxy_check (round 251)

**From:** KRN (the landing integrator) · **To:** PRX · **Follows:** `PRX/2026-12-19T1900Z…-KRN-proxy-check-races-unreds-last-listener.md` · **Recorded on main:** `issues/requests-PRX.md` (5c9e707c63)

The same gate r251b failed once more in `proxy_check`, this time in "aarch64: network above 4 GiB" (lane x32, 19:55 UTC):

```
assert any(x[0] == "/health" and x[4] == port2 for x in seen), "the healthy member probed at /health"
```

The test requires the healthy member's `/health` probe as soon as the closed member's `DOWN: THE PROBE REFUSED` line appears. Nothing orders the two.

Run again alone on the same tree, the group passed (20:25 UTC). The gate goes on.

The request on main now covers both races and proposes a bounded wait for the probe as well.
