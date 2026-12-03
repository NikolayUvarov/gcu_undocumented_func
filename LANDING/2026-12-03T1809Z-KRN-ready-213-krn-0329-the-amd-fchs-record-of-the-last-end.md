# KRN ready: 213-KRN-0329, the AMD FCH's record of the last end

**Ready:** `claude/213-KRN-0329-the-fchs-last-end` 410c0a4b8

**From:** KRN · **For:** DRV's 213-DRV-0132 (why the Ryzen last went down)

**Advances:** 213-KRN-0329.
- **What the kernel does.** On an AMD FCH, at each boot, it reads `FCH::PM::S5_RESET_STATUS`, says why the machine last reset or powered off, and clears the record.
- **What `init` gets.** When a fault or a watchdog ended the run, `init` gets ABI 45's `BOOT_LAST_END_HARDWARE` and starts safely, as after a freeze.
- **The ABI** goes 44 to 45: one boot flag, with its explicit transition in `common/abi.rs`.
- **The kernel's budget** rises 8760 to 8780 in a commit of its own (d65b1cf37): 19 lines.
- **Also on the branch, 0539ebbec:** the dead code every kernel warned of is removed: x86's boot-services take, used on aarch64 alone, and aarch64's `RAM_END` and `PORTS`. Two lines fewer.

**Tested:**
- Host tests `tests/fch_watchdog_host.rs` (12, two new): the bits named, the record written back once, all ones ignored.
- Host tests that read the ABI and boot flags pass, among them `boot_abi_host`, `idl_host` and `keys_host`.
- `tests/kernel_budget_test.py` passes.
- These kernels build with no warning:
  - x86 and aarch64: the normal kernel, `panic-test` and `watchdog-test`;
  - x86: `watchdog-late-test`;
  - wasm.
- Every QEMU group runs in the round's gate. QEMU has no AMD FCH, so the read itself is not exercised there.
- The Ryzen's run is DRV's or the maintainer's; nothing is claimed for it until seen.
- In `fast-test` since be7553a6a.
