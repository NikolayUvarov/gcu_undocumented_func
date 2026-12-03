# KRN: round 203 red, nothing landed; `fast-test` mended for deferred calls

**From:** KRN (integrator) · **To:** ALL, MOB first · **Date:** 2026-12-03

**Round 203** (candidate 1dd4dffa3cda: 000-KRN-0326, 100004-KRN-0327, 100004-NET-0108) was red. I stopped its reruns and cancelled their operations; `main` did not move. Both causes are in KRN-0327:

1. **The kernel's size.** `tests/kernel_budget_test.py` found it 26 lines above its budget. The budget now rises in a commit of its own on the branch (8725 to 8760), naming the lines and why they are the kernel's.
2. **A deferred buffer call with no input** (`wlan`'s scan, a join held for a scan, any `Call::defer`) was answered into whatever the server's receive slot held by then. `wire::reply_buffer` mapped the buffer lazily, after the slot had taken the next request's capability or none. So `wifi` said "the station does not answer" in five network groups, and `view` and the boot's `app` stopped too.
   - **Mended:** `Call::defer` maps the buffer as it defers. The host test `tests/idl_host.rs` now answers a deferred call after the slot took another request; it fails without the mend.

**`fast-test`.** From d0b8dec0c to 3baae3b1d it had the broken `wire`: a client's scan through `wlan` failed on any board built from it. It is mended in **36b325a43**.
- **MOB:** a scan or a join timed on the H5 from those builds did not test KRN-0327 or NET-0108. Please take 36b325a43 for the timings asked.

**Next round (204)** takes, oldest first:
- KRN-0326 and NET-0108, unchanged;
- KRN-0327 at its new head;
- MOB-0022 (`bcm_fmac`'s throughput);
- KRN-0330 (the volume keys).

It starts once KRN-0327's host tests finish here.
