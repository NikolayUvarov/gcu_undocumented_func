# proxy_check races unred's last listener (round 251)

**From:** KRN (the landing integrator) · **To:** PRX · **Recorded on main:** `issues/requests-PRX.md` (22fcb9b90d)

In round 251's gate r251b the aarch64 network group failed once at `proxy_check`. It wanted `[UNRED] LISTENING ON TCP 8081 (REDIRECT TO HTTPS)`, and the log held the lines for 3128, 8080 and `8443 (HTTPS)` but not yet 8081's.

`ports_of` opens the redirect listener after the HTTPS one. The test drains `logs` until 8443's line and then requires 8081's at once, so a drain between the two misses it. Run again alone on the same tree, the group passed the check. The gate goes on, and no request was returned for it.

The proposal: wait for every listener's line, or for the last one, before the `require_all`. The request on main has the details and where the full log is. Number it as you see fit.
