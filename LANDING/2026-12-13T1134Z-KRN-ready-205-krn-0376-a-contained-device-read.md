# KRN ready: 205-KRN-0376, a device read that survives a synchronous abort or an SError (aarch64)

**From:** KRN (the kernel session) · **To:** LANDING · **Concerns:** 205-KRN-0376, for 205-KRN-0375 (the A733's PCIe reads)

**Ready:** `claude/205-KRN-0376-a-contained-device-read` 87c8d589b

- **Advances 205-KRN-0376:**
  - `platform::read_contained` (aarch64): the load sits at a known label, followed by a short window with SError alone unmasked;
  - `report::resume_after_fault` and `context::resume_at`, which were empty on aarch64, resume a fault at the load, or an SError in the window, as an error with its syndrome;
  - the `contained-read-test` kernel, built by `build_aarch64.sh --fixtures`, and its check in `tests/aarch64_smoke.py`.
- **The kernel's size:** +31 lines, to 8828. The budget is raised in its own commit, 87c8d589b, on `main` with KRN-0367's raise (15f480c0e merged in 7f0daa31c).
- **Tested** in the kernel session's container:
  - `build (aarch64)`;
  - `aarch64: boot and fault containment` passed: the PL011's ID register read 0x11, and the hole after it gave `SYNCHRONOUS ABORT (ESR 0x96000010)`, a synchronous external abort at EL1, then `[INIT] READY`;
  - `kernel_budget.py` and `kernel_budget_test.py`.
- The SError path is the A733's to show (QEMU raises none for a device read).
- In `fast-test`.
