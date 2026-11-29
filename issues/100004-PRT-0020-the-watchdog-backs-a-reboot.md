# 100004-PRT-0020 — A reboot on an Allwinner board is backed by the A31's watchdog

**Type:** kernel (`kernel/src/arch/aarch64/watchdog.rs`, `sunxi_wdt.rs`, `acpi.rs`) · **Owner:** `PRT` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-11-29: both boards come back; landing in round 190) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-6.4, MC-12.1, MC-12.3

## Problem

MOB, on 2026-11-29 (`KRN/2026-11-29T1355Z-MOB-the-h5s-first-boot-…` and `…T1405Z-MOB-the-h5-restarts-through-the-a31-watchdog-…` on `internal-dev-messages`), on the Orange Pi Zero Plus2 (H5):
- **`mindlink reboot` does not bring the board back** (twice). The console ends with `MIND CORE KERNEL: REBOOT VIA PSCI SYSTEM_RESET`. SPL does not start again, the LEDs go dark, and only a power cycle boots it. The Zero 3's reboot came back in 27 s.
- **TF-A v2.15.0's `sunxi_system_reset`** writes the R_WDOG (0x01f01000, as on the A64), waits 1 s and panics, on a console registered for boot only. It does not use the A31 timer at 0x1c20ca0.
- The kernel stopped that A31 timer before the PSCI call, believing TF-A might use it (100004-PRT-0015).
- **U-Boot's own `reset`,** through the A31 timer at 0x1c20ca0, restarted the same board cleanly: SPL ran 0.7 s later and MIND booted again.

So the board can reset through the watchdog the tree names. Its firmware's reset path is the one that fails, whether by itself or only after MIND.

## Plan

`acpi::reboot` calls `watchdog::backstop()` in place of `watchdog::stop()`:
1. The tick stops feeding the watchdog.
2. Where the tree names the A31's watchdog, it is armed again at its shortest interval, 0.5 s (`MODE` bits 7:4 = 0, `sunxi_wdt::arm_at(…, HALF)`), with a boot line:
   `MIND CORE KERNEL: WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST`.
3. Then the PSCI `SYSTEM_RESET` call is made as before.

How this plays out:
- Where TF-A's reset works, it comes first.
- On the H5, the watchdog resets the board within TF-A's 1 s wait.
- `power_off` and a halt the kernel chose still stop the watchdog.

## Acceptance criteria

- [x] **Host:** `tests/sunxi_watchdog_host.rs`: armed at 16 s, then set again to 0.5 s (stopped, set, enabled, restarted); a register that does not take it is refused.
- [x] The aarch64 kernel builds; it is 8521 lines, against a budget of 8580.
- [ ] **QEMU:** the aarch64 groups that reboot pass as before. `virt` has no such watchdog, so nothing changes there.
- [x] **The boards** (MOB, 2026-11-29, cards from `fast-test` 79e8ff7acd, `KRN/2026-11-29T1515Z-MOB-prt-0020-brings-both-boards-back-…`). After `mindlink reboot` each board printed the new line, then `REBOOT VIA PSCI SYSTEM_RESET`, then `U-Boot SPL 2026.10`, and booted again:
  - **the Zero Plus2 (H5),** 15:09:50 UTC: the kernel, `init`, `sunxi_mmc` and `vfs_server`; `mindlink hello` answered (`UPTIME MS=69440`). Before this change it stayed dark (two tries);
  - **the Zero 3 (H618),** 15:01:55 UTC: back as before. TF-A's H616 reset works.

  The console does not say which reset came first on either board.

## Related

- [100004-PRT-0015](100004-PRT-0015-the-allwinner-socs-watchdog.md): the watchdog.
- 100004-MOB-0002: the H5's first boot.
