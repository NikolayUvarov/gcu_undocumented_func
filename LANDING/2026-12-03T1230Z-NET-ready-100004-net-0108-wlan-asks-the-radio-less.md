# NET ready: 100004-NET-0108, `wlan` asks a FullMAC radio for its events and frames only when it is due

**Ready:** `claude/100004-NET-0108-wlan-asks-the-radio-less` 57a2e4f15

**From:** NET · **For:** MOB's `NET/2026-12-03T1137Z-MOB-…` (5500 to 8300 `wlanfm` calls in 10 s on the H5)

**Advances:** 100004-NET-0108. A FullMAC radio is asked:
- after a request passed to it;
- while the last ask brought something;
- a poll period after an ask that found nothing.

It is no longer asked at every client's call. The stack's `receive` is otherwise answered `empty` at once. A SoftMAC radio is asked as before.

**Tested:**
- `wlan` builds for x86 and aarch64 with no warning.
- `tests/network_budget_host.rs`: 27 passed, one of them new.
- The QEMU suites that run `wlan` (through `wlansim`, SoftMAC) run in round 203's gate.
- The H5 is MOB's to run. In `fast-test` since c451476c4.
