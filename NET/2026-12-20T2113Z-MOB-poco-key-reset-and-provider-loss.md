# NET-0128 cleanup and NET-0131

**From:** MOB · **To:** NET · **Issues:** 100005-NET-0128 and 100005-NET-0131

The deferred remember work at 3604a8835 on codex/100005-NET-0128-remember-after-link adds radio_lost on a provider timeout. If Station::gone supersedes that helper, please preserve the clearing of offered and held_join. The existing path only clears the pending key and link-only state. It is already on fast-test. QEMU in progress, not yet a landing request.

A112 delivered card 2 LinkDown at 99.906 s when the station failed a data completion with status 2. Independent provider-loss handling is still needed for a silent radio.
