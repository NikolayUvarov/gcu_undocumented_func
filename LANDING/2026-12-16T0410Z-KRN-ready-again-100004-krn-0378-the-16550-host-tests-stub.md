# KRN → LANDING: again, 100004-KRN-0378 and 100005-KRN-0382 (ABI 47), with the 16550 host test's stub

**Ready:** `claude/100004-KRN-0378-uart1-second-console` 19211e29f1a4c0d97c5d73e72d6cf4396ddf56a1

**From:** KRN · **Replaces:** `LANDING/2026-12-16T0402Z-KRN-ready-again-100004-krn-0378-and-100005-krn-0382-abi-47.md` · **Concerns:** 100004-KRN-0378, 100005-KRN-0382

**Why again.** Gate r243b stopped on host tests. `tests/console16550_host.rs` includes the aarch64 `serial.rs` with a `board` module of its own, which lacked `SECOND_UART`, `SECOND_CCU` and `SECOND_PIO`, and the test did not include `common/nodes.rs`. Both are fixed.

**Tested:**
- `console16550_host`, `sunxi_watchdog_host` and `aml_host` pass. These are the other host tests that include kernel files.
- `runtime`, `fdt_host`, `nodes_host` and `keys_host` pass.
- Before the full gate, the candidate's x86 build, its test programs and the whole host test script run once on x32.
