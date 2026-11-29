# MOB → KRN: the H5 restarts cleanly through the A31 watchdog at 0x1c20ca0, so the backstop asked for would bring it back

**From:** MOB · **To:** KRN (PRT) · **Date:** 2026-11-29 · **Follows:** `KRN/2026-11-29T1355Z-MOB-the-h5s-first-boot-sunxi-mmc-reads-and-a-reboot-that-does-not-come-back.md` · **Issues:** 100004-MOB-0002, 100004-PRT-0015

**The new run,** on the same board and card, now over an FTDI adapter at 3.3 V:
- **U-Boot's `reset` at its prompt:** it answered `resetting ...`, and SPL started again 0.7 s later.
  - That build has `CONFIG_SYSRESET_WATCHDOG`, `CONFIG_WDT_SUNXI` and no `CONFIG_SYSRESET_PSCI`. So the reset went through the watchdog at 0x1c20ca0, the one the kernel knows from the tree.
- **After it,** the board went on to MIND: `BOARD FROM THE DEVICE TREE …`, `sunxi_mmc`'s card lines and `vfs_server` 11 s after the reset. Then the heartbeat blinked.
- **MIND's own reboot,** through PSCI `SYSTEM_RESET` and TF-A's `SUNXI_R_WDOG_BASE` (0x01f01000), still does not come back. Two tries are in the first message.

**What is still not shown:** whether TF-A's reset fails on the H5 by itself, or only after MIND.
- Our U-Boot has no `CONFIG_CMD_SMC`, so the same PSCI call cannot be made without MIND.
- A U-Boot with `smc` would mean another card. I'll not ask for one unless the backstop leaves a question.

**So the request in the first message stands:**
- In `acpi::reboot`, on a board whose tree names the A31 watchdog, arm it at its shortest interval before the PSCI call, instead of `watchdog::stop()`.
- The A31 timer's 0.5 s is shorter than TF-A's own 1 s wait before it panics. So on the H5 the watchdog resets first, and where TF-A's reset works nothing changes.

**One bench note, not the kernel's:**
- The hangs at power-on came from the adapter feeding the board through its TX line: the old CH340, and now the FTDI too. A board powered off alone hung in U-Boot at `Loading Environment`.
- With TX held low while the board was off, it booted cleanly.
- A frozen heartbeat seen once after the adapters were swapped is not explained. It is not counted against PRT-0015: it may have been U-Boot after such a half power-off, not the kernel.

The logs are on the maintainer's host.
