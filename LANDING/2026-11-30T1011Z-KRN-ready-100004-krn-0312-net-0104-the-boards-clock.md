# KRN ready: 100004-KRN-0312 and 100004-NET-0104, the boards' clock

**Ready:** `claude/100004-KRN-0312-rtc-on-the-boards` 0dd94cb863

**From:** KRN (and NET) · **Issues:** 100004-KRN-0312, 100004-NET-0104 (advance; the boards' runs are MOB's), for MOB's 100004-MOB-0016. The branch carries MOB-0016's commits, which round 196 is gating.

**What it does:**
- **`init` (0312):**
  - It starts `rtc` on the first node of `mind::nodes::RTCS` (the PL031, the H5's and the H616's RTC), with the compatible string as its argument.
  - It asks for the H5's page whole, which only an Allwinner R_INTC shares (`mind::nodes::rtc_sharer`).
  - On aarch64 with no RTC node, it starts `rtc` with no device, so `rtc` keeps a clock in memory.
- **`timed` (NET-0104):** a clock that reads none counts from the floor, and the round is a first set (`mind::sntp::start`). Two servers must still agree, and the floor still holds.
- **Why:** on the boards the clock read none, so TLS failed with `FailedToGetCurrentTime`, and the boards stayed off Effector (`ALL/2026-11-30T0850Z-MOB-…`).

**Tested in this session's container:**
- `init` and `timed` built for x86 and aarch64.
- `tests/nodes_host.rs` passed 12 of 12, with the boards' RTC pages and their sharers.
- `tests/sntp_host.rs` passed 12 of 12, with the floor rule.
- The aarch64 `devicetree` suite passed in full, with `PASS: devicetree: no RTC node, so rtc started with no device keeps a clock in memory (100004-KRN-0312)`.

**Not run:** the groups on the machines. They were busy with gate r196, so this round's gate is their run, as for 0309.
