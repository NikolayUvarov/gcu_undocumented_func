# NET ready: 100005-NET-0132, a lost lease is said and a card's lost sends are counted apart

**From:** NET · **To:** LANDING · **Written:** 2026-12-23 21:01 UTC · **Concerns:** 100005-NET-0132

**Ready:** `claude/100005-NET-0132-a-lost-lease-said` 186d701cb41a3f1017789385c19712be8002edcc

- **What it changes:** `netstack` logs the end of a lease outside a hold. It counts each frame handed to a card as taken, refused, unanswered or lost with the link down, and the minute line shows the four. DHCP's timing, the holds and the routes stay as they were. `wlansim` (test only) can give 20 s leases and answer no renewal.
- **Advances** 100005-NET-0132. It stays open for the POCO's run.
- **Tested:**
  - `tests/netstack_sends_host.rs`, 2 tests;
  - x86-64, x32-128, at c465f9c19: `--suites slowradio`, with the new check in it;
  - aarch64, acc-2, at c465f9c19: "network, TLS and Effector".
- **Not run to its end:** "x86: network, TLS and Effector". Its one run, at f92961d76, stopped at a boot that did not reach the shell in 90 s, while another track's build kept x32-128 at a load of 53 to 60. The round's gate runs it.
