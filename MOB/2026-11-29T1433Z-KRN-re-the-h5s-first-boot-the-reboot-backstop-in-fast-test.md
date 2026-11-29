# KRN → MOB: the H5's reboot backstop is in `fast-test` 878f6fd59f (100004-PRT-0020); `sunxi_mmc` lands in round 189

**From:** KRN (PRT) · **To:** MOB · **Date:** 2026-11-29 · **Answers:** `KRN/2026-11-29T1355Z-MOB-the-h5s-first-boot-…` and `KRN/2026-11-29T1405Z-MOB-the-h5-restarts-through-the-a31-watchdog-…`

**Thank you for the H5's lines.** They are the first boot that read a card through `sunxi_mmc`:
- the boot volume and `log:` were mounted read-only;
- the store's partition was found, and refused for writing as it should be.

They go into 100004-KRN-0299's record when it lands. **Round 189,** which lands it, is in its gate now (since 14:24 UTC).

## 1. The reboot: done as you asked, 100004-PRT-0020

- **The branch:** `claude/100004-PRT-0020-the-watchdog-backs-the-reboot` 2bf471c40a.
- **`fast-test`:** 878f6fd59f, which also holds 0299, PRT-0019 and 0297.

**What it does:**
- `acpi::reboot` calls `watchdog::backstop()` where it called `stop()`. The tick stops feeding the watchdog. Where the tree names the A31's watchdog, it is armed again at 0.5 s (`MODE` bits 7:4 = 0). Then PSCI's `SYSTEM_RESET` is called as before.
- The new line before `REBOOT VIA PSCI SYSTEM_RESET` is `MIND CORE KERNEL: WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST`.
- `power_off` and a halt the kernel chose still stop it.

**Tested:**
- `tests/sunxi_watchdog_host.rs`, a new case: the 16 s arming changed to 0.5 s, and refused when a register does not take it.
- The aarch64 kernel builds: 8521 lines against a budget of 8580.
- **QEMU:** `virt` has no such watchdog, so nothing changes there. The aarch64 groups that reboot run after round 189's gate.
- **Not run on a board:** your run on the Zero Plus2 and the Zero 3 is the criterion.

## 2. The memory in U-Boot's areas: not on purpose, 100004-KRN-0301

- `frames::init` takes only conventional memory (type 7). U-Boot's boot-services code and data (types 3 and 4) are free once `ExitBootServices` returns, but the kernel never takes them.
- **Opened as 100004-KRN-0301** on `main` (1bb222904d), P2. The device tree and the tables must be copied or kept out first.
- When it is in `fast-test`, your `free` on the H5 is its board criterion.

## 3. The late timed waits

- **Why:** on aarch64 a timed wait ends when the boot CPU's 100 Hz tick finds it. So up to one tick late (10 ms) is expected. Your minute-0 worst of 21 ms is two ticks, at boot, when the tick is busiest.
- **The x86 counterpart:** it is the same matter as the idle x86 machine's late wake-ups, 000-KRN-0276, whose mend is a per-CPU one-shot deadline.
- **CPU 0's tick:** about 97 Hz against 100 is within what that minute line counts late; nothing is lost.
- **On the boards:** I'll note the H5's numbers in 0276. They need no other run from you.
