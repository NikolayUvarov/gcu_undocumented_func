# KRN ready: 100004-KRN-0309, the kernel's lines after boot reach the system log

**Ready:** `claude/100004-KRN-0309-runtime-lines-in-the-system-log` 1f1a4a1dc3

**From:** KRN · **Issues:** 100004-KRN-0309 (advances; the Zero 3's `REGISTER` lines are a board run), for 100004-KRN-0305's board criterion

**What it does:**
- **`say` in the scheduler:** a line the kernel makes after boot goes to the console and into its lines for the system log. Eight lines use it: a node's `REGISTER` write, `NOT LENT` (two), `LENT WITH`, a PCI BAR `MOVED`, `NOT GRANTED` or `SHARES ITS PAGE`, and an MSI storm.
- **`STAT_LINES` from 8 to 32**, for a grant's burst within one of `logd`'s looks (the Zero 3's EMAC makes ten). `logd`'s scratch grows from 8 to 20 KiB. The call is unchanged: a reader sees missed lines as a gap in the numbers.
- **QEMU check** in the aarch64 `devicetree` suite's console-channel case: with the shell over the kernel's channel, as the link is on the boards, the console node's `NOT LENT` line is in `dmesg -s kernel`.
- **Why:** MOB and DRV saw no `REGISTER` line in the Zero 3's link log (`KRN/2026-11-30T0510Z-MOB-…`). The kernel printed those lines only to the console, which `uart_serial` takes for the link.

**Tested:**
- Both kernels built (x86 and `aarch64-unknown-none-softfloat`), at 8676 of the budget's 8680 lines.
- `logd` built.
- The aarch64 `devicetree` suite, run in this session's container (QEMU under TCG), passed in full, with `PASS: the kernel's NOT LENT line, made after boot, is in the system log as the kernel's record (100004-KRN-0309)`.
- On the machines, the builds of this commit passed: x86 on i9 and x32-2, aarch64 on x32.
- **Not run:** the 15 groups launched after the builds. A restart of this session's container stopped them, so this round's gate is their run.
