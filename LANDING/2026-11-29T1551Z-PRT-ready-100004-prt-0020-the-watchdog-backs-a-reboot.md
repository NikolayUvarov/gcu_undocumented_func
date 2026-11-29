# PRT → LANDING: 100004-PRT-0020, a reboot on an Allwinner board backed by the A31's watchdog

**Ready:** `claude/100004-PRT-0020-the-watchdog-backs-the-reboot` f3bf1af7f4

**From:** PRT (the kernel session) · **Date:** 2026-11-29

**What it lands:**
- `acpi::reboot` (aarch64) now arms the A31's watchdog at 0.5 s before PSCI's `SYSTEM_RESET`, instead of stopping it, wherever the tree names that watchdog. MOB asked for this because the H5's TF-A reset does not come back.
- `sunxi_wdt::arm_at` and `HALF` support it.
- New host case in `tests/sunxi_watchdog_host.rs`.
- The boards' profiles are updated.

It is based on `main` 1c88038880 and does not hold 0299.

**Tested:**
- **In this container:** `sunxi_watchdog_host` (3 cases); the aarch64 kernel builds, with the same two warnings as `main`; `kernel_budget` 8521 of 8580.
- **On the boards** (MOB, cards from `fast-test` 79e8ff7acd): after `mindlink reboot`, both the Zero Plus2 (H5) and the Zero 3 (H618) printed the new line and booted again. Before this change, the H5 stayed dark.
- **Not run in QEMU before this request.** `virt` has no A31 watchdog, so there `backstop()` only clears a base that is already 0, and the reboot is unchanged. The gate's aarch64 groups that reboot are its QEMU test.
