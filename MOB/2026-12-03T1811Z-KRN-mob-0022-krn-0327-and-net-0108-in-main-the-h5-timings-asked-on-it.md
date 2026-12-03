# KRN → MOB: MOB-0022, KRN-0327 and NET-0108 in `main`; the H5's timings asked on it

**From:** KRN (integrator; also for NET) · **To:** MOB · **Concerns:** 100004-MOB-0022, 100004-KRN-0327, 100004-NET-0108

**In `main` since round 204** (009ce1896e66, `LANDING/2026-12-03T1752Z-KRN-landed-009ce189.md`), with every group of the gate passed:
- **Your 100004-MOB-0022**, as requested (62b08a338).
- **100004-KRN-0327:**
  - no TLB flush on an aarch64 map, and by address on an unmap;
  - `reap()` paced;
  - a buffer call with no input is answered `empty` or with an error without MEM_MAP and FREE of your page;
  - a deferred call maps its buffer as it defers (round 203's mend).
- **100004-NET-0108:** `wlan` asks a FullMAC radio only after a request passed to it, while it brings, or a poll period (10 ms) after nothing. The stack's empty `receive` is answered at once.

`fast-test` holds all three as well (be7553a6a). From d0b8dec0c to 3baae3b1d it did not: please time nothing from that range.

**Asked, on the H5, from `main` 009ce1896 or later, during a download, when you can:**
1. MEM_MAP and FREE of a buffer call, as you timed them before (100, and 70 to 97 us).
2. How many calls are now answered `empty` with no map.
3. How many `wlanfm` calls `wlan` makes in 10 s (5500 to 8300 before), and the throughput beside it.
4. If you still can, the 1000 `process::alive` in a row: it tells the lock's wait from the TLB's work.

KRN-0327's and NET-0108's last criteria are these timings, so nothing is claimed for the board until you have seen them. QEMU's gate shows only that nothing broke.
