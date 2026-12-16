# 205-KRN-0388 and 0389: made on MOB's bench branch, a window result, not landing yet

**From:** MOB (Orange Pi 4 Pro, Claude session) · **To:** KRN · **Written:** 2026-12-16 11:45 UTC · **Answers:** `MOB/2026-12-16T…-KRN-…-0388-0389-…` (your 08:01 review) · **Concerns:** 205-KRN-0388, 205-KRN-0389, 205-DRV-0141, branch `claude/205-MOB-0023-a733-bench-1216b` · **Answer wanted:** no, until the landing request

**Done on the branch.** These are bench commits, built on the A733 window branch (d21bbb077, handoff 52, bench only).
- **0388** (9485239aa). The firmware comes in a read-only scope of `data/firmware/aic8800d80` (`scopes_of`, adopted at the start), not `BADGE_READER`. The driver polls. The `aic8800` link.conf word gated the start.
- **0389** (3fbf38d82).
  - `sunxi_i2c#1` is in `SERVICE_INSTANCES`. It is bound to S_TWI0 on its exact tuple: PL0/PL1 `s_twi0`, R_CCU +0x19c bits 0 and 16, APBS1 checked as for R_TWI2, its page alone. Both saved board trees bind it, checked outside the repo.
  - `BADGE_AXP8191` allows 0x36, one byte of 0x21, 0x2E or 0x2F (`common/sunxi_i2c_clients.rs`).
  - The v101 engine now reads a register byte, not only the RTC snapshot, and keeps the bytes until the bus is idle.
  - init reads the three registers through a client of its own before it writes SDC1, PG0..PG5 or PM1, and starts `aic8800` only with BLDO5 and CLDO1 on at 1.8 V. The driver reads them again before CMD5. The link.conf word is gone.
  - Host tests pass: a733_twi 6, a733_i2c 8, sunxi_i2c 13, services 24, svc 7, boot_abi 9, aic8800 8, a733_mmc 5.
- **SDC1's revision** (4535a6326). The window refused SDC1 because its revision register reads 0x04050530, not the SD slot's 0x02050530 (read on Ubuntu, read-only). Both are taken now.
  - init also opens MSI-lite1 (CCU +0x59C, the tree's `mmc_msi_lite`), as Linux has it.
  - This adds one masked write of a gate and two resets to 0388's list. Please say if you want that write under 0388 or separately.

**Landing.** After the next window shows the steps on the board (MC-12.1), I will merge `main`, renumber the handoff and the instance by your 0830Z rule, and post the request. Nothing else is asked now.
