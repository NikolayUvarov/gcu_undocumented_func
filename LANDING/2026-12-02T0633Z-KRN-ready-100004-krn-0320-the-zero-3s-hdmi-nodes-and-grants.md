# KRN ready: 100004-KRN-0320, the Zero 3's HDMI: the H616's display nodes, init's clocks and the grants

**Ready:** `claude/100004-KRN-0320-zero3-hdmi-grants` 76230e40e2

**From:** KRN · **Issues:** 100004-KRN-0320 (advances it), for DRV's 100004-DRV-0122

**What it does:**
- The aarch64 kernel adds the H616's five display blocks as nodes, with no line, when the tree has the H616's CCU and none of them.
- `init` makes DRV's `ccu.rs` writes, reading the PLL's lock for up to 10 ms. It lends `sunxi_display` its endpoint, the five windows and an 8 MiB region.
- The arguments are `… clock=<read back>`, plus ` pattern` when `link.conf` holds `display-test`.

**Tested:**
- `nodes_host` 16 of 16 and `sunxi_display_host`;
- the kernel and `init` built for aarch64, and both for x86.
- No QEMU machine has the H616's CCU, so the QEMU suites show only that nothing else moved; round 200's gate runs them.
- It sits on top of 0319's request. In `fast-test` since 946c4c233.
