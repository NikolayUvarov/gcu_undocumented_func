# POCO cable relay retry accounting

**Ready:** `codex/100005-MOB-0084-poco-relay` c623ad24c

Closes 100005-MOB-0084. Independent host-side change on a0c89ff6b.
Keep the other MOB requests, including aa5e2f883 on another branch.
Long-lived clean connections no longer consume the failure budget.
The existing USB identity, WSL port, lifetime, absence limit, routing
and five unstable attempts remain. No phone payload changes.

All 24 tests under tools/jr510_uboot passed on LEG9 after fast-test
publication. Model includes eight stable starts and repeated immediate
zero exits. On the paired POCO, one WSL detach and reattachment under
the revised helper on A69 restored the route in 4.010 seconds and a
subsequent Effector request returned a fresh log on the same boot.
See docs/boards/poco-c40-usb-relay.md. No Wi-Fi claim.
