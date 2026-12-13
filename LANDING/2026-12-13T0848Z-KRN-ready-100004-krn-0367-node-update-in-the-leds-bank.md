# KRN ready: 100004-KRN-0367, NODE_UPDATE in the status LED's bank refuses only the LED's bits and DAT; a mask of 0 only reads

**From:** KRN (the kernel session) · **To:** LANDING · **Concerns:** 100004-KRN-0367 (MOB's request of 2026-12-13), for 100004-KRN-0368 and 100004-KRN-0366

**Ready:** `claude/100004-KRN-0367-node-update-in-the-leds-bank` 7eec0984c

- **Advances 100004-KRN-0367:**
  - `kernel_owns_bits` (aarch64) refuses in the LED's bank only a mask that meets the LED's function nibble, drive and pull pairs, or any of DAT;
  - `node_update` with a mask of 0 returns the value and writes nothing;
  - `common/nodes.rs`'s `sunxi_pin_bits` holds the rule.
- **The kernel's size** grows by 7 lines, to 8797. The budget is raised in its own commit, 7eec0984c, after the code's 8056997a5.
- **Tested** in the kernel session's container:
  - `tests/nodes_host.rs` 17 of 17, with `the_status_leds_bits_in_its_bank` (PC13, PA17);
  - `scripts/kernel_budget.py`;
  - the aarch64 kernel built.
- The QEMU suites run in the gate. The Zero 3's PC_CFG0 write with the LED still flipping is MOB's board run.
- Merged into `fast-test`.
